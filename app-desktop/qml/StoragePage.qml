// Storage (ADR-0009): what's kept on this device. Sections down the left, as
// in Settings: saved routes (open one in place of the route on the chart,
// rename, delete), tracks (show one on the chart or clear it, rename, delete; FR-NAV-005), the
// markers (show one on the chart or clear it, rename, delete), dashboards (in
// their swipe order, moved up or down, shown, renamed, deleted; with the grid each was made on),
// and charts (remove the charts of one title, FR-CHM-004). What's on the chart now says so on its row, and a tap on that badge
// goes to it on the chart. Routes, tracks and markers can be
// searched by name and sorted by date or name; under the sections, the space used and free.
//
// Import and export (FR-NAV-007, ADR-0009 §4), each section its own kind: Export turns the rows
// into tick boxes, then writes what's ticked into one GPX file; Import reads one and shows that
// kind from it to add. Dashboards go in a file of their own (.owdash), for another screen. Both start in the folder last used on this device. The file is picked
// in the system's dialog on Windows, and elsewhere in the app's own list of places: this device
// and any USB drive or SD card, with their folders (places.rs).
//
// Each row's buttons are the same in all three: Load puts it on the chart,
// Clear takes it off (it's kept); the On the chart badge goes to it there. Loading a route, or
// clearing it, with changes not saved on the chart asks to save them first.
import QtQuick
import "DashLayout.js" as L

Rectangle {
    id: page

    required property var core
    // The window: formatting (nmText, pastTime, positionText), the marker icons, and going to
    // the chart (openSavedRoute, showTrack, showMarker).
    required property var app

    color: Theme.c("#f4f6f8")

    // The row picked: "route:<id>", "track:<id>", "marker:<index>" or "chart:<title>"; one at a time.
    property string picked: ""
    property bool renaming: false
    property bool deleteAsked: false
    onPickedChanged: { renaming = false; deleteAsked = false }
    onVisibleChanged: { picked = ""; exporting = false; placesFor = ""; if (visible) countUse() }

    // The section shown: "routes", "tracks", "markers", "dashboards" or "charts".
    property string section: "routes"
    onSectionChanged: { picked = ""; exporting = false; search = ""; searching = false }
    readonly property var sections: [
        { "id": "routes", "title": "Routes", "count": core.savedRoutes.length },
        { "id": "tracks", "title": "Tracks", "count": core.tracks.length },
        { "id": "markers", "title": "Markers", "count": core.markers.length },
        { "id": "dashboards", "title": "Dashboards", "count": dashRows.length },
        { "id": "charts", "title": "Charts", "count": (core.charts.on_device || []).reduce((n, d) => n + d.charts, 0) }
    ]
    // "routes" → "route", for the keys and the words.
    readonly property string kind: section.slice(0, -1)
    function counted(n, what) { return n === 1 ? "1 " + what : n + " " + what + "s" }
    function sizeText(bytes) {
        if (bytes >= 1e9) return (bytes / 1e9).toFixed(1) + " GB"
        const mb = bytes / 1e6
        if (mb < 0.1) return "under 0.1 MB"
        return (mb < 10 ? mb.toFixed(1) : Math.round(mb)) + " MB"
    }

    // ---- The space used and free (under the sections), counted when shown and after changes. ----
    property var use: ({})
    function countUse() { use = core.diskUse() }
    Timer {
        id: useTimer
        interval: 1000
        onTriggered: if (page.visible) page.countUse()
    }
    Connections {
        target: page.core
        function onChartsChanged() { useTimer.restart() }
        function onSavedChanged() { useTimer.restart() }
    }
    readonly property var chartJob: core.charts.job || null

    // ---- Export: the rows ticked (their keys, as `picked`), then one file of them. ----
    property bool exporting: false
    property var chosen: []
    // ---- Search and sort: the rows shown, as the lists' models. Exporting
    // and its tick box for all work on the rows shown. ----
    property string search: ""
    // The search box is open (the spyglass shows it).
    property bool searching: false
    // "date" or "name", for all three lists; `sortUp`: oldest or A first. A sort picked starts
    // the way it's mostly wanted (newest first, A to Z); picked again, it turns round.
    property string sortBy: "date"
    property bool sortUp: false
    function sortOn(by) {
        if (sortBy === by) sortUp = !sortUp
        else { sortBy = by; sortUp = by === "name" }
    }
    function arrange(items, nameOf, dateOf) {
        const q = search.trim().toLowerCase()
        const out = items.filter(x => q === "" || nameOf(x).toLowerCase().includes(q))
        const dir = sortUp ? 1 : -1
        if (sortBy === "name") out.sort((a, b) => dir * nameOf(a).localeCompare(nameOf(b)) || dateOf(b) - dateOf(a))
        else out.sort((a, b) => dir * (dateOf(a) - dateOf(b)))
        return out
    }
    readonly property var routeRows: arrange(core.savedRoutes, r => r.name, r => r.saved_unix || 0)
    readonly property var trackRows: arrange(core.tracks, t => t.name, t => t.start_unix || 0)
    // Markers dropped together keep their order.
    readonly property var markerRows: arrange(core.markers.map((m, i) => ({ "m": m, "index": i })),
                                              x => app.markerName(x.m), x => (x.m.at_unix || 0) + x.index * 1e-6)
    // The dashboards, in their swipe order (the user's order: no sorting or search).
    readonly property var dashboards: app.dashboardsItem
    readonly property var dashRows: dashboards ? dashboards.allDashes : []
    // How many swipe on the Dashboard page: the last of them can't be hidden.
    readonly property int dashShownCount: dashRows.filter(d => !d.hidden).length
    readonly property var dashKeys: dashRows.map(d => "dashboard:" + d.id)
    readonly property var routeKeys: routeRows.map(r => "route:" + r.id)
    readonly property var trackKeys: trackRows.map(t => "track:" + t.id)
    readonly property var markerKeys: markerRows.map(x => "marker:" + x.index)
    readonly property var sectionKeys: section === "routes" ? routeKeys : section === "tracks" ? trackKeys
                                       : section === "markers" ? markerKeys
                                       : section === "dashboards" ? dashKeys : []
    // Charts: by size (largest first to start) or name, searched by name.
    property string chartSortBy: "size"
    property bool chartSortUp: false
    function chartSortOn(by) {
        if (chartSortBy === by) chartSortUp = !chartSortUp
        else { chartSortBy = by; chartSortUp = by === "name" }
    }
    readonly property var chartRows: {
        const q = search.trim().toLowerCase()
        const out = (core.charts.on_device || []).filter(d => q === "" || d.title.toLowerCase().includes(q))
        const dir = chartSortUp ? 1 : -1
        if (chartSortBy === "name") out.sort((a, b) => dir * a.title.localeCompare(b.title))
        else out.sort((a, b) => dir * (a.size - b.size) || a.title.localeCompare(b.title))
        return out
    }
    readonly property int sectionTotal: section === "routes" ? core.savedRoutes.length
                                        : section === "tracks" ? core.tracks.length
                                        : section === "markers" ? core.markers.length
                                        : section === "dashboards" ? dashRows.length
                                        : (core.charts.on_device || []).length
    // How many rows the search leaves.
    readonly property int sectionShown: section === "charts" ? chartRows.length : sectionKeys.length
    function toggle(key) {
        chosen = chosen.includes(key) ? chosen.filter(k => k !== key) : chosen.concat([key])
    }
    function startExport() {
        picked = ""
        chosen = sectionKeys
        exporting = true
    }
    function chosenOf(prefix) { return chosen.filter(k => k.startsWith(prefix)).map(k => k.slice(prefix.length)) }
    // The dashboards ticked, whole, in their order.
    function chosenDashboards() {
        const ids = chosenOf("dashboard:")
        return dashRows.filter(d => ids.includes(d.id)).map(d => {
            const c = JSON.parse(JSON.stringify(d))
            delete c.made
            return c
        })
    }
    function exportChosen(file) {
        core.exportTo(file, chosenOf("route:"), chosenOf("track:"), chosenOf("marker:").map(Number), chosenDashboards())
        exporting = false
    }
    readonly property string exportName: "OpenWater " + section + " " + Qt.formatDate(new Date(), "yyyy-MM-dd")
    readonly property string fileExtension: section === "dashboards" ? ".owdash" : ".gpx"
    // Where the files go: the system's dialogs on Windows; elsewhere the app's own list of
    // places (a USB drive, this device), as a kiosk has no desktop to show a dialog.
    readonly property bool canTransfer: !app.fileDialogs || pickerLoader.status === Loader.Ready
    Loader {
        id: pickerLoader
        active: page.app.fileDialogs
        source: "FilePicker.qml"
    }
    function importPick() {
        if (app.fileDialogs) pickerLoader.item.dashboards = section === "dashboards"
        if (app.fileDialogs) pickerLoader.item.open(core.transferFolder())
        else placesFor = "import"
    }
    function exportPick() {
        if (app.fileDialogs) pickerLoader.item.dashboards = section === "dashboards"
        if (app.fileDialogs) pickerLoader.item.save(core.transferFolder(), exportName + fileExtension)
        else placesFor = "export"
    }
    // Both start in the folder last used on this device (setting "files.folder"). It isn't
    // shown on the page: the lists here are what's kept in the app, not
    // that folder's files; the dialog or the list says where it is.
    function folderOf(file) { const s = file.toString(); return s.slice(0, s.lastIndexOf("/")) }
    // ---- The app's own list of places: "import" or "export" while it's open. The core looks
    // for drives while it is, and closing it unmounts the ones it opened, so a drive can be
    // taken out straight after. ----
    property string placesFor: ""
    onPlacesForChanged: core.placesWatch(placesFor !== "")
    readonly property var places: core.places
    readonly property var placeOpen: (places.places || []).find(p => p.id === places.open) || null
    readonly property bool hasDrive: (places.places || []).some(p => p.kind !== "device")
    function placeName(p) {
        if (p.kind === "device") return "This device"
        return (p.kind === "sd" ? "SD card" : "USB drive") + (p.label ? " " + p.label : "")
    }
    // Where the list is: "This device / Documents / OpenWater".
    readonly property string placeWhere: placeOpen
        ? placeName(placeOpen) + (places.folder ? " / " + places.folder.split("/").join(" / ") : "") : ""
    // A folder on this device used is the one to start in next time (not a drive's: it goes).
    function rememberFolder() {
        if (places.open === "device" && places.path) core.setSetting("files.folder", places.path)
    }
    // The files listed to import: the section's kind (dashboards files for Dashboards, else GPX).
    readonly property var placeFiles: (places.files || []).filter(f =>
        f.name.toLowerCase().endsWith(".owdash") === (section === "dashboards"))
    function placeRead(path) {
        rememberFolder()
        core.importReadPath(path)
        placesFor = ""
    }
    function placeExport() {
        rememberFolder()
        core.placeExport(exportName, chosenOf("route:"), chosenOf("track:"), chosenOf("marker:").map(Number), chosenDashboards())
        exporting = false
        placesFor = ""
    }
    Connections {
        target: pickerLoader.item
        function onSaveChosen(file) { page.core.setTransferFolder(page.folderOf(file)); page.exportChosen(file) }
        function onOpenChosen(file) { page.core.setTransferFolder(page.folderOf(file)); page.core.importRead(file) }
    }

    component PageButton: AppButton {
        width: labelWidth + 36
        height: 44
    }
    component Heading: Text {
        topPadding: 12
        font.pixelSize: 19
        font.bold: true
        color: Theme.c("#1b1f24")
    }
    // A tick box: ticked, or not, or (`partly`, some of what it stands for) a dash; or (not
    // `enabled`) faded.
    component TickBox: Rectangle {
        property bool ticked: false
        property bool partly: false
        width: 26; height: 26
        radius: 6
        color: ticked || partly ? Theme.keep("#1d4ed8") : Theme.c("#ffffff")
        border.width: 2
        border.color: ticked || partly ? Theme.keep("#1d4ed8") : Theme.c("#8c96a0")
        opacity: enabled ? 1 : 0.4
        Rectangle {
            visible: parent.partly && !parent.ticked
            anchors.centerIn: parent
            width: 12; height: 3; radius: 1.5
            color: Theme.keep("#ffffff")
        }
        // Drawn, not a "✓" character: not every font has one.
        Canvas {
            visible: parent.ticked
            anchors.fill: parent
            readonly property color ink: Theme.keep("#ffffff")
            onInkChanged: requestPaint()
            onPaint: {
                const g = getContext("2d")
                g.reset()
                g.lineCap = "round"
                g.lineJoin = "round"
                g.strokeStyle = ink
                g.lineWidth = 3
                g.beginPath()
                g.moveTo(6.5, 13.5)
                g.lineTo(11, 18)
                g.lineTo(19.5, 8.5)
                g.stroke()
            }
        }
    }
    // A tick box for all of a list: ticked when they all are, a dash when some are; a tap ticks
    // them all, or (all ticked) none. `keys`: the list's; `ticked`: those ticked. `onRight`: on the
    // right, over the rows' own tick boxes, with its words before it.
    component TickAll: Item {
        id: tickAll
        property alias text: tickAllText.text
        property var keys: []
        property var ticked: []
        property bool onRight: false
        signal toggled(var keys)
        readonly property int count: keys.filter(k => ticked.includes(k)).length
        width: parent.width
        height: 48
        enabled: keys.length > 0
        opacity: enabled ? 1 : 0.5
        TickBox {
            id: tickAllBox
            x: tickAll.onRight ? parent.width - width - 14 : 12
            anchors.verticalCenter: parent.verticalCenter
            ticked: tickAll.keys.length > 0 && tickAll.count === tickAll.keys.length
            partly: tickAll.count > 0
        }
        Text {
            id: tickAllText
            x: tickAll.onRight ? 12 : tickAllBox.x + tickAllBox.width + 12
            width: parent.width - tickAllBox.width - 38
            anchors.verticalCenter: parent.verticalCenter
            horizontalAlignment: tickAll.onRight ? Text.AlignRight : Text.AlignLeft
            elide: Text.ElideRight
            font.pixelSize: 16
            color: Theme.c("#1b1f24")
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: tickAll.toggled(tickAllBox.ticked ? [] : tickAll.keys)
        }
    }
    // "On the chart", with a piece of its line (`swatch`, if it has one) in front; a tap goes there.
    // A dashboard's says "Shown" instead (`label`).
    component OnChart: Rectangle {
        id: onChart
        property string label: "On the chart"
        property color swatch: "transparent"
        property color casing: "transparent"
        signal tapped()
        width: onChartRow.implicitWidth + 20
        height: 26
        radius: 13
        color: Theme.c("#e6f4ea")
        border.color: Theme.c("#8cc79f")
        Row {
            id: onChartRow
            anchors.centerIn: parent
            spacing: 6
            Rectangle {
                visible: onChart.swatch.a > 0
                anchors.verticalCenter: parent.verticalCenter
                width: 16; height: 6; radius: 3
                color: onChart.swatch
                border.width: 1
                border.color: onChart.casing
            }
            Text {
                text: onChart.label
                font.pixelSize: 13
                color: Theme.c("#14532d")
            }
        }
        TapHandler {
            id: onChartTap
            gesturePolicy: TapHandler.ReleaseWithinBounds
            margin: 8
            onTapped: onChart.tapped()
        }
        // Pressed: darker, as a button.
        Rectangle {
            anchors.fill: parent
            radius: parent.radius
            color: Theme.c("#1a000000")
            visible: onChartTap.pressed
        }
    }
    // A row of the list: grey, lighter when picked; a tap picks it or puts it back. While
    // exporting, a tick box on the right instead, which a tap turns on or off. `onChart`: shown
    // on the chart now, which a badge at the top says; `badgeRoom` is the room to leave for it.
    component ListRow: Rectangle {
        id: row
        required property string key
        property bool onChart: false
        property alias swatch: onChartBadge.swatch
        property alias casing: onChartBadge.casing
        property alias badgeText: onChartBadge.label
        // A tap on the badge: to it on the chart.
        signal showTapped()
        readonly property real badgeRoom: onChart ? onChartBadge.width + 8 : 0
        readonly property bool isPicked: page.picked === key && !page.exporting
        // A grip of dots on the left, to drag the row to another place in the list (as
        // Settings → Connections). `gripPressed`/`gripMoved` give the finger's y in the list's
        // own coordinates, which don't move as the row is drawn moved (`shift`).
        property bool draggable: false
        property bool dragged: false
        property real shift: 0
        signal gripPressed(real y)
        signal gripMoved(real y)
        signal gripReleased()
        signal gripCanceled()
        readonly property bool gripShown: draggable && !page.exporting
        default property alias content: rowColumn.data
        width: parent.width
        height: rowColumn.implicitHeight + 24
        radius: 10
        color: isPicked ? Theme.c("#e3eaf0") : Theme.c("#ffffff")
        border.color: dragged ? Theme.keep("#ea580c") : isPicked ? Theme.c("#8c96a0") : Theme.c("#dde3e8")
        border.width: dragged ? 2 : 1
        z: dragged ? 2 : 0
        transform: Translate {
            y: row.shift
            Behavior on y {
                enabled: !row.dragged
                NumberAnimation { duration: 120; easing.type: Easing.OutQuad }
            }
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: {
                if (page.exporting) page.toggle(row.key)
                else page.picked = row.isPicked ? "" : row.key
            }
        }
        Column {
            id: rowColumn
            anchors {
                left: parent.left; right: parent.right; top: parent.top; margins: 12
                rightMargin: page.exporting ? 52 : 12
                leftMargin: row.gripShown ? 44 : 12
            }
            spacing: 6
        }
        // The grip: two columns of dots, the usual sign of "drag me".
        Grid {
            visible: row.gripShown
            anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
            columns: 2
            spacing: 4
            Repeater {
                model: 6
                Rectangle { width: 5; height: 5; radius: 2.5; color: Theme.c("#9aa5ae") }
            }
        }
        // The grip's area, the row's full height. A MouseArea (it gets touches too) that keeps
        // the drag from the page's scrolling (preventStealing), and the tap from the row.
        MouseArea {
            visible: row.gripShown
            anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
            width: 44
            preventStealing: true
            cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
            function listY(m) { return mapToItem(row.parent, 0, m.y).y }
            onPressed: (m) => row.gripPressed(listY(m))
            onPositionChanged: (m) => { if (pressed) row.gripMoved(listY(m)) }
            onReleased: row.gripReleased()
            onCanceled: row.gripCanceled()
        }
        OnChart {
            id: onChartBadge
            visible: row.onChart
            enabled: !page.exporting
            onTapped: row.showTapped()
            anchors { right: parent.right; top: parent.top; margins: 12; rightMargin: page.exporting ? 52 : 12 }
        }
        TickBox {
            visible: page.exporting
            anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
            ticked: page.chosen.includes(row.key)
        }
    }
    // ---- The section list, on the left (as Settings) ----
    Rectangle {
        id: sectionList
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
        width: Math.min(220, page.width * 0.3)
        color: Theme.c("#e9edf0")
        Column {
            id: sectionColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 12 }
            Text {
                leftPadding: 16
                bottomPadding: 8
                text: "Storage"
                font.pixelSize: 22
                font.bold: true
                color: Theme.c("#1b1f24")
            }
            Repeater {
                model: page.sections
                Rectangle {
                    id: sectionRow
                    required property var modelData
                    readonly property bool current: page.section === modelData.id
                    width: sectionList.width
                    height: 56
                    color: current ? Theme.c("#ffffff") : "transparent"
                    Text {
                        anchors { left: parent.left; leftMargin: 16; right: sectionCount.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        elide: Text.ElideRight
                        text: sectionRow.modelData.title
                        font.pixelSize: 17
                        font.bold: sectionRow.current
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        id: sectionCount
                        anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                        visible: sectionRow.modelData.count > 0
                        text: sectionRow.modelData.count
                        font.pixelSize: 15
                        color: Theme.c("#5b6670")
                    }
                    TapHandler { onTapped: page.section = sectionRow.modelData.id }
                }
            }
        }
        // The space used and free on this device; not when there's no room under the sections (a
        // short screen with the keyboard up).
        Column {
            id: useColumn
            visible: sectionColumn.y + sectionColumn.height + 8 <= sectionList.height - useColumn.height - 16
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 16 }
            spacing: 6
            Text {
                text: "On this device"
                font.pixelSize: 14
                font.bold: true
                color: Theme.c("#5b6670")
            }
            Repeater {
                model: [
                    { "label": "Charts", "bytes": page.use.charts },
                    { "label": "Saved", "bytes": page.use.saved },
                    { "label": "Weather", "bytes": page.use.weather },
                    { "label": "Free", "bytes": page.use.free }
                ]
                Item {
                    id: useRow
                    required property var modelData
                    width: parent.width
                    height: 22
                    Text {
                        anchors { left: parent.left; right: useBytes.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                        elide: Text.ElideRight
                        text: useRow.modelData.label
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        id: useBytes
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        text: useRow.modelData.bytes >= 0 ? page.sizeText(useRow.modelData.bytes) : "—"
                        font.pixelSize: 15
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                }
            }
        }
    }

    // A borderless button with a drawn icon: "search" (a spyglass). `on`: what it opens is open.
    component IconButton: AppButton {
        id: iconButton
        property string icon: ""
        property bool on: false
        width: 44; height: 44
        frame: 0
        fill: on ? Theme.c("#dde3e8") : "transparent"
        accessibleName: icon === "search" ? "Search" : icon
        Canvas {
            id: iconCanvas
            anchors.centerIn: parent
            width: 24; height: 24
            readonly property color ink: Theme.c("#1b1f24")
            onInkChanged: requestPaint()
            onPaint: {
                const g = getContext("2d")
                g.reset()
                g.strokeStyle = ink
                g.lineWidth = 2.5
                g.lineCap = "round"
                if (iconButton.icon === "search") {
                    g.beginPath(); g.arc(10, 10, 7, 0, 2 * Math.PI); g.stroke()
                    g.beginPath(); g.moveTo(15.2, 15.2); g.lineTo(21.5, 21.5); g.stroke()
                }
            }
        }
    }
    // A borderless sort button: its name, and on the one sorting, an arrow (up: oldest or A first).
    component SortButton: AppButton {
        id: sortButton
        property string words: ""
        property bool on: false
        property bool up: false
        width: sortLabel.implicitWidth + 50
        height: 44
        frame: 0
        accessibleName: words + (on ? (up ? ", lowest first" : ", highest first") : "")
        Text {
            id: sortLabel
            text: sortButton.words
            anchors { left: parent.left; leftMargin: 10; verticalCenter: parent.verticalCenter }
            font.pixelSize: 16
            font.bold: sortButton.on
            color: Theme.c("#1b1f24")
        }
        // Drawn, not "↑": not every font has one. Room kept for it, so the button doesn't move.
        Canvas {
            visible: sortButton.on
            anchors { left: sortLabel.right; leftMargin: 6; verticalCenter: parent.verticalCenter }
            width: 14; height: 18
            readonly property color ink: Theme.c("#1b1f24")
            readonly property bool up: sortButton.up
            onInkChanged: requestPaint()
            onUpChanged: requestPaint()
            onPaint: {
                const g = getContext("2d")
                g.reset()
                g.strokeStyle = ink
                g.lineWidth = 2.2
                g.lineCap = "round"
                g.lineJoin = "round"
                const tip = up ? 2 : 16, tail = up ? 16 : 2, wing = up ? 7 : 11
                g.beginPath(); g.moveTo(7, tail); g.lineTo(7, tip); g.stroke()
                g.beginPath(); g.moveTo(2, wing); g.lineTo(7, tip); g.lineTo(12, wing); g.stroke()
            }
        }
    }

    // ---- The section's list ----
    Flickable {
        anchors { left: sectionList.right; right: parent.right; top: parent.top; bottom: parent.bottom }
        contentHeight: column.implicitHeight + 32
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        Column {
            id: column
            x: 24
            y: 16
            width: Math.min(640, parent.width - 48)
            spacing: 10

            Text {
                text: page.sections.find(s => s.id === page.section).title
                font.pixelSize: 22
                font.bold: true
                color: Theme.c("#1b1f24")
            }
            // Import and Export (while exporting, what to do with the rows ticked), the search and
            // the sort, in one row.
            Flow {
                visible: page.section === "charts" || page.canTransfer || page.sectionTotal > 1
                width: parent.width
                spacing: 8
                // Charts: to the chart manager, in Import and Export's place.
                PageButton {
                    visible: page.section === "charts"
                    text: "Get charts"
                    onClicked: page.app.page = "charts"
                }
                PageButton {
                    visible: !page.exporting && page.canTransfer && page.section !== "charts"
                    text: "Import"
                    onClicked: page.importPick()
                }
                PageButton {
                    visible: !page.exporting && page.canTransfer && page.section !== "charts"
                    text: "Export"
                    onClicked: page.startExport()
                }
                Text {
                    visible: page.exporting
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                    text: page.section === "dashboards"
                          ? "Check the dashboards to put in the file. Another screen with this app can import it."
                          : "Check the " + page.section + " to put in the file. Other apps and chartplotters can open it (GPX)."
                }
                Rectangle {
                    readonly property bool active: page.chosen.length > 0
                    visible: page.exporting
                    width: exportText.implicitWidth + 40
                    height: 44
                    radius: 8
                    color: Theme.c("#1e2a33")
                    opacity: active ? 1 : 0.4
                    Text {
                        id: exportText
                        anchors.centerIn: parent
                        text: page.chosen.length > 0 ? "Export " + page.counted(page.chosen.length, page.kind) : "Export"
                        font.pixelSize: 16
                        color: Theme.c("white")
                    }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: if (parent.active) page.exportPick()
                    }
                }
                PageButton {
                    visible: page.exporting
                    text: "Cancel"
                    onClicked: page.exporting = false
                }
                // Search (once there's more than one): the spyglass opens a box beside it; closing
                // it clears it.
                Row {
                    visible: page.sectionTotal > 1 && page.section !== "dashboards"
                    spacing: 4
                    IconButton {
                        icon: "search"
                        on: page.searching
                        onClicked: {
                            page.searching = !page.searching
                            if (page.searching) searchInput.forceActiveFocus()
                            else page.search = ""
                        }
                    }
                    Rectangle {
                        visible: page.searching
                        width: 200
                        height: 44
                        radius: 8
                        color: Theme.c("#ffffff")
                        border.color: searchInput.activeFocus ? Theme.c("#1e2a33") : Theme.c("#8c96a0")
                        TextInput {
                            id: searchInput
                            anchors { left: parent.left; leftMargin: 12; right: parent.right; rightMargin: 12; verticalCenter: parent.verticalCenter }
                            text: page.search
                            onTextEdited: page.search = text
                            font.pixelSize: 16
                            color: Theme.c("#1b1f24")
                            clip: true
                            selectByMouse: true
                            maximumLength: 100
                        }
                    }
                }
                Row {
                    visible: page.sectionTotal > 1 && page.section !== "charts" && page.section !== "dashboards"
                    SortButton {
                        words: "Date"
                        on: page.sortBy === "date"
                        up: page.sortUp
                        onClicked: page.sortOn("date")
                    }
                    SortButton {
                        words: "Name"
                        on: page.sortBy === "name"
                        up: page.sortUp
                        onClicked: page.sortOn("name")
                    }
                }
                Row {
                    visible: page.sectionTotal > 1 && page.section === "charts"
                    SortButton {
                        words: "Size"
                        on: page.chartSortBy === "size"
                        up: page.chartSortUp
                        onClicked: page.chartSortOn("size")
                    }
                    SortButton {
                        words: "Name"
                        on: page.chartSortBy === "name"
                        up: page.chartSortUp
                        onClicked: page.chartSortOn("name")
                    }
                }
            }
            Text {
                visible: page.core.savedError !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                color: Theme.c("#b42318")
                text: page.core.savedError
            }
            Note {
                visible: page.sectionTotal > 0 && page.sectionShown === 0 && page.search !== ""
                text: "No " + page.section + " named like \u201c" + page.search.trim() + "\u201d."
            }
            TickAll {
                visible: page.exporting && page.sectionKeys.length > 0
                onRight: true
                text: page.search.trim() !== "" ? "All " + page.section + " shown" : "All " + page.section
                keys: page.sectionKeys
                ticked: page.chosen
                onToggled: keys => page.chosen = keys
            }

            // ---- Routes ----
            Column {
                visible: page.section === "routes"
                width: parent.width
                spacing: 10
                Note {
                    text: page.core.savedRoutes.length === 0
                          ? "No saved routes yet. Make a route on the chart, then save it from the route's Settings."
                          : page.app.routeFollowing ? "Stop following the route on the chart to load another."
                          : page.app.wps.length === 0 ? ""
                          : "Loading one replaces the route on the chart."
                    visible: text !== "" && !page.exporting
                }
                Repeater {
                    model: page.routeRows
                    ListRow {
                        id: routeRow
                        required property var modelData
                        key: "route:" + modelData.id
                        onChart: modelData.id === page.core.settings["nav.route_saved"]
                        swatch: page.app.routeColour
                        onShowTapped: page.app.showRouteOnChart()
                        Text {
                            width: parent.width
                            rightPadding: routeRow.badgeRoom
                            wrapMode: Text.WordWrap
                            font.pixelSize: 17
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            textFormat: Text.PlainText
                            text: routeRow.modelData.name
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            text: [page.app.nmText(routeRow.modelData.length_m),
                                   routeRow.modelData.points === 1 ? "1 route point" : routeRow.modelData.points + " route points",
                                   routeRow.modelData.saved_unix ? "saved " + page.app.pastTime(routeRow.modelData.saved_unix) : ""]
                                  .filter(t => !!t).join(" · ")
                        }
                        // Renaming: the name in a box, Save name or Cancel.
                        Rectangle {
                            visible: routeRow.isPicked && page.renaming
                            width: parent.width
                            height: 48
                            radius: 8
                            color: Theme.c("#ffffff")
                            border.color: Theme.c("#8c96a0")
                            TextInput {
                                id: renameInput
                                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                                verticalAlignment: TextInput.AlignVCenter
                                font.pixelSize: 17
                                color: Theme.c("#1b1f24")
                                clip: true
                                selectByMouse: true
                                maximumLength: 200
                                property string doneText: "Save name"
                                onAccepted: routeRow.rename()
                            }
                        }
                        Text {
                            visible: routeRow.isPicked && page.deleteAsked
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 15
                            font.bold: true
                            color: Theme.c("#b42318")
                            text: "Delete this saved route? This can't be undone."
                        }
                        Flow {
                            visible: routeRow.isPicked
                            width: parent.width
                            spacing: 8
                            PageButton {
                                visible: !page.renaming && !page.deleteAsked && !page.app.routeFollowing
                                text: routeRow.onChart ? "Clear" : "Load"
                                onClicked: page.routeAct(routeRow.onChart ? { "action": "clear" }
                                                                          : { "action": "load", "id": routeRow.modelData.id })
                            }
                            PageButton {
                                visible: !page.deleteAsked
                                text: page.renaming ? "Save name" : "Rename"
                                onClicked: {
                                    if (page.renaming) { routeRow.rename(); return }
                                    renameInput.text = routeRow.modelData.name
                                    page.renaming = true
                                    renameInput.forceActiveFocus()
                                    renameInput.selectAll()
                                }
                            }
                            PageButton {
                                visible: page.renaming || page.deleteAsked
                                text: page.deleteAsked ? "Keep it" : "Cancel"
                                onClicked: { page.renaming = false; page.deleteAsked = false }
                            }
                            PageButton {
                                visible: !page.renaming
                                text: page.deleteAsked ? "Confirm" : "Delete"
                                ink: Theme.c("#b42318")
                                onClicked: {
                                    if (!page.deleteAsked) { page.deleteAsked = true; return }
                                    page.core.routeSavedDelete(routeRow.modelData.id)
                                    page.picked = ""
                                }
                            }
                        }
                        function rename() {
                            const name = renameInput.text.trim()
                            if (name !== "" && name !== modelData.name) page.core.routeSavedRename(modelData.id, name)
                            page.picked = ""
                        }
                    }
                }

            }

            // ---- Tracks ----
            Column {
                visible: page.section === "tracks"
                width: parent.width
                spacing: 10
                Note {
                    visible: page.core.tracks.length === 0
                    text: page.app.recording ? "The track being recorded is added here when you stop it."
                          : "No tracks yet. Tap your boat on the chart and choose Record track."
                }
                Repeater {
                    model: page.trackRows
                    ListRow {
                        id: trackRow
                        required property var modelData
                        readonly property var t: modelData
                        key: "track:" + modelData.id
                        onChart: t.shown
                        onShowTapped: page.app.showTrack(t.id)
                        swatch: Theme.keep("#facc15")
                        casing: Theme.keep("#713f12")
                        Text {
                            width: parent.width
                            rightPadding: trackRow.badgeRoom
                            wrapMode: Text.WordWrap
                            font.pixelSize: 17
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            textFormat: Text.PlainText
                            text: trackRow.t.name
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            text: [page.app.nmText(trackRow.t.length_m),
                                   trackRow.t.start_unix && trackRow.t.end_unix ? page.app.durationText(trackRow.t.end_unix - trackRow.t.start_unix) : "",
                                   trackRow.t.start_unix ? page.app.pastTime(trackRow.t.start_unix) : ""]
                                  .filter(x => !!x).join(" · ")
                        }
                        Rectangle {
                            visible: trackRow.isPicked && page.renaming
                            width: parent.width
                            height: 48
                            radius: 8
                            color: Theme.c("#ffffff")
                            border.color: Theme.c("#8c96a0")
                            TextInput {
                                id: trackRenameInput
                                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                                verticalAlignment: TextInput.AlignVCenter
                                font.pixelSize: 17
                                color: Theme.c("#1b1f24")
                                clip: true
                                selectByMouse: true
                                maximumLength: 200
                                property string doneText: "Save name"
                                onAccepted: trackRow.rename()
                            }
                        }
                        Text {
                            visible: trackRow.isPicked && page.deleteAsked
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 15
                            font.bold: true
                            color: Theme.c("#b42318")
                            text: "Delete this track? This can't be undone."
                        }
                        Flow {
                            visible: trackRow.isPicked
                            width: parent.width
                            spacing: 8
                            PageButton {
                                visible: !page.renaming && !page.deleteAsked
                                text: trackRow.t.shown ? "Clear" : "Load"
                                onClicked: page.core.trackShow(trackRow.t.id, !trackRow.t.shown)
                            }
                            PageButton {
                                visible: !page.deleteAsked
                                text: page.renaming ? "Save name" : "Rename"
                                onClicked: {
                                    if (page.renaming) { trackRow.rename(); return }
                                    trackRenameInput.text = trackRow.t.name
                                    page.renaming = true
                                    trackRenameInput.forceActiveFocus()
                                    trackRenameInput.selectAll()
                                }
                            }
                            PageButton {
                                visible: page.renaming || page.deleteAsked
                                text: page.deleteAsked ? "Keep it" : "Cancel"
                                onClicked: { page.renaming = false; page.deleteAsked = false }
                            }
                            PageButton {
                                visible: !page.renaming
                                text: page.deleteAsked ? "Confirm" : "Delete"
                                ink: Theme.c("#b42318")
                                onClicked: {
                                    if (!page.deleteAsked) { page.deleteAsked = true; return }
                                    page.core.trackDelete(trackRow.t.id)
                                    page.picked = ""
                                }
                            }
                        }
                        function rename() {
                            const name = trackRenameInput.text.trim()
                            if (name !== "" && name !== t.name) page.core.trackRename(t.id, name)
                            page.picked = ""
                        }
                    }
                }

            }

            // ---- Markers: on the chart (from zoom 10) until cleared from it. ----
            Column {
                visible: page.section === "markers"
                width: parent.width
                spacing: 10
                Note {
                    visible: page.core.markers.length === 0
                    text: "No markers yet. Tap the chart or your boat and choose Marker."
                }
                Repeater {
                    model: page.markerRows
                    ListRow {
                        id: markerRow
                        required property var modelData
                        readonly property var m: modelData.m
                        key: "marker:" + modelData.index
                        onChart: m.shown !== false
                        onShowTapped: page.app.showMarker(modelData.index)
                        Item {
                            width: parent.width
                            height: Math.max(40, markerText.implicitHeight)
                            Image {
                                id: markerIcon
                                anchors.verticalCenter: parent.verticalCenter
                                width: 36; height: 36
                                source: page.app.fileUrl(page.app.markerIcons[markerRow.m.icon] || page.app.markerIcons["marker"])
                            }
                            Column {
                                id: markerText
                                anchors { left: markerIcon.right; leftMargin: 12; right: parent.right; verticalCenter: parent.verticalCenter }
                                spacing: 2
                                Text {
                                    width: parent.width
                                    rightPadding: markerRow.badgeRoom
                                    elide: Text.ElideRight
                                    font.pixelSize: 17
                                    font.bold: true
                                    color: Theme.c("#1b1f24")
                                    text: page.app.markerName(markerRow.m)
                                }
                                // What it marks (when its name doesn't say), when, and where.
                                Text {
                                    width: parent.width
                                    wrapMode: Text.WordWrap
                                    font.pixelSize: 14
                                    color: Theme.c("#5b6670")
                                    text: [page.app.markerName(markerRow.m) !== page.app.markerLabel(markerRow.m.icon)
                                           ? page.app.markerLabel(markerRow.m.icon) : "",
                                           markerRow.m.at_unix ? page.app.pastTime(markerRow.m.at_unix) : "",
                                           page.app.positionText(markerRow.m.lat, markerRow.m.lon)]
                                          .filter(x => !!x).join(" · ")
                                }
                            }
                        }
                        Rectangle {
                            visible: markerRow.isPicked && page.renaming
                            width: parent.width
                            height: 48
                            radius: 8
                            color: Theme.c("#ffffff")
                            border.color: Theme.c("#8c96a0")
                            TextInput {
                                id: markerRenameInput
                                anchors { fill: parent; leftMargin: 12; rightMargin: 44 }
                                verticalAlignment: TextInput.AlignVCenter
                                font.pixelSize: 17
                                color: Theme.c("#1b1f24")
                                clip: true
                                selectByMouse: true
                                maximumLength: 200
                                property string doneText: "Save name"
                                onAccepted: markerRow.rename()
                            }
                        }
                        Text {
                            visible: markerRow.isPicked && page.deleteAsked
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 15
                            font.bold: true
                            color: Theme.c("#b42318")
                            text: "Delete this marker? This can't be undone."
                        }
                        Flow {
                            visible: markerRow.isPicked
                            width: parent.width
                            spacing: 8
                            PageButton {
                                visible: !page.deleteAsked && !page.renaming
                                text: markerRow.m.shown !== false ? "Clear" : "Load"
                                onClicked: page.core.markerShow(markerRow.modelData.index, markerRow.m.at_unix, markerRow.m.shown === false)
                            }
                            PageButton {
                                visible: !page.deleteAsked
                                text: page.renaming ? "Save name" : "Rename"
                                onClicked: {
                                    if (page.renaming) { markerRow.rename(); return }
                                    markerRenameInput.text = page.app.markerName(markerRow.m)
                                    page.renaming = true
                                    markerRenameInput.forceActiveFocus()
                                    markerRenameInput.selectAll()
                                }
                            }
                            PageButton {
                                visible: page.renaming || page.deleteAsked
                                text: page.deleteAsked ? "Keep it" : "Cancel"
                                onClicked: { page.renaming = false; page.deleteAsked = false }
                            }
                            PageButton {
                                visible: !page.renaming
                                text: page.deleteAsked ? "Confirm" : "Delete"
                                ink: Theme.c("#b42318")
                                onClicked: {
                                    if (!page.deleteAsked) { page.deleteAsked = true; return }
                                    page.core.markerDelete(markerRow.modelData.index, markerRow.m.at_unix)
                                    page.picked = ""
                                }
                            }
                        }
                        function rename() {
                            const name = markerRenameInput.text.trim()
                            if (name !== "" && name !== page.app.markerName(m)) page.core.markerRename(modelData.index, m.at_unix, name)
                            page.picked = ""
                        }
                    }
                }
            }
            // ---- Dashboards: in the order they swipe, each with the grid it was
            // made on (cells of about 1 cm, so roughly the screen's size); dragged by the grip on
            // the left to another place, as connections are. ----
            Column {
                id: dashList
                visible: page.section === "dashboards"
                width: parent.width
                spacing: 10
                // Dragging a row: it follows the finger at once (no long press), the others slide
                // aside to show where it will go, and the order changes when it's let go.
                property int dragFrom: -1       // the index being dragged
                property int dragTo: -1         // where it would go if let go now
                property real dragDy: 0         // how far it has been moved
                property real dragStep: 0       // its height and the gap: how far others slide
                property real startY: 0
                function dropTarget() {
                    const row = dashRepeater.itemAt(dragFrom)
                    if (!row) return dragFrom
                    const middle = row.y + row.height / 2 + dragDy
                    let to = dragFrom
                    for (let j = 0; j < dashRepeater.count; j++) {
                        const r = dashRepeater.itemAt(j)
                        if (!r || j === dragFrom) continue
                        const mid = r.y + r.height / 2
                        if (j > dragFrom && middle > mid) to = j
                        if (j < dragFrom && middle < mid && to === dragFrom) to = j
                    }
                    return to
                }
                function shiftOf(j) {
                    if (dragFrom < 0) return 0
                    if (j === dragFrom) return dragDy
                    if (dragFrom < dragTo && j > dragFrom && j <= dragTo) return -dragStep
                    if (dragTo < dragFrom && j >= dragTo && j < dragFrom) return dragStep
                    return 0
                }
                // Let go: the row stays where it was dropped until the new order arrives.
                function drop() {
                    if (dragTo >= 0 && dragTo !== dragFrom) {
                        page.dashboards.moveDash(page.dashRows[dragFrom].id, dragTo - dragFrom)
                        dashDropTimer.restart()
                    } else {
                        endDrag()
                    }
                }
                function endDrag() { dragFrom = -1; dragTo = -1; dragDy = 0 }
                readonly property var rows: page.dashRows
                onRowsChanged: endDrag()
                Timer { id: dashDropTimer; interval: 1500; onTriggered: dashList.endDrag() }
                Note {
                    visible: text !== ""
                    text: page.importNote
                }
                Note {
                    visible: !page.exporting && page.dashRows.length > 1
                    text: "In the order they swipe on the Dashboard page. Drag one by the dots on its left to change the order."
                }
                Repeater {
                    id: dashRepeater
                    model: page.dashRows
                    ListRow {
                        id: dashRow
                        required property var modelData
                        required property int index
                        readonly property var made: L.rule(page.core, "made_on", { "dash": modelData })
                        key: "dashboard:" + modelData.id
                        draggable: page.dashRows.length > 1 && !page.renaming
                        dragged: dashList.dragFrom === index
                        shift: dashList.shiftOf(index)
                        onGripPressed: (y) => {
                            dashDropTimer.stop()
                            dashList.startY = y
                            dashList.dragStep = height + dashList.spacing
                            dashList.dragDy = 0
                            dashList.dragTo = index
                            dashList.dragFrom = index
                        }
                        onGripMoved: (y) => {
                            if (dashList.dragFrom !== index) return
                            dashList.dragDy = y - dashList.startY
                            dashList.dragTo = dashList.dropTarget()
                        }
                        onGripReleased: dashList.drop()
                        onGripCanceled: dashList.endDrag()
                        // Shown on the Dashboard page (it swipes there), as "On the chart" elsewhere.
                        onChart: !modelData.hidden
                        badgeText: "Shown"
                        onShowTapped: page.dashboards.showDash(modelData.id)
                        Text {
                            width: parent.width
                            rightPadding: dashRow.badgeRoom
                            wrapMode: Text.WordWrap
                            font.pixelSize: 17
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            textFormat: Text.PlainText
                            text: dashRow.modelData.name
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            text: !dashRow.made ? "" : [
                                dashRow.modelData.made ? "Made for this screen"
                                    : "Built on a " + dashRow.made.cols + " × " + dashRow.made.rows + " grid (about a "
                                      + dashRow.made.inches + "″ screen)",
                                page.counted(dashRow.made.tiles, "tile")].join(" · ")
                        }
                        // Renaming: the name in a box, Save name or Cancel.
                        Rectangle {
                            visible: dashRow.isPicked && page.renaming
                            width: parent.width
                            height: 48
                            radius: 8
                            color: Theme.c("#ffffff")
                            border.color: Theme.c("#8c96a0")
                            TextInput {
                                id: dashNameInput
                                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                                verticalAlignment: TextInput.AlignVCenter
                                font.pixelSize: 17
                                color: Theme.c("#1b1f24")
                                clip: true
                                selectByMouse: true
                                maximumLength: 40
                                property string doneText: "Save name"
                                onAccepted: dashRow.rename()
                            }
                        }
                        Text {
                            visible: dashRow.isPicked && page.deleteAsked
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 15
                            font.bold: true
                            color: Theme.c("#b42318")
                            text: "Delete this dashboard? This can't be undone."
                        }
                        Flow {
                            visible: dashRow.isPicked
                            width: parent.width
                            spacing: 8
                            PageButton {
                                visible: !page.renaming && !page.deleteAsked && !dashRow.modelData.hidden
                                text: "Show"
                                onClicked: page.dashboards.showDash(dashRow.modelData.id)
                            }
                            // Hidden: kept here, left out of the Dashboard page's swipe. The last
                            // one shown stays (the page always has one).
                            PageButton {
                                visible: !page.renaming && !page.deleteAsked
                                         && (dashRow.modelData.hidden || page.dashShownCount > 1)
                                text: dashRow.modelData.hidden ? "Unhide" : "Hide"
                                onClicked: page.dashboards.hideDash(dashRow.modelData.id, !dashRow.modelData.hidden)
                            }
                            PageButton {
                                visible: !page.deleteAsked
                                text: page.renaming ? "Save name" : "Rename"
                                onClicked: {
                                    if (page.renaming) { dashRow.rename(); return }
                                    dashNameInput.text = dashRow.modelData.name
                                    page.renaming = true
                                    dashNameInput.forceActiveFocus()
                                    dashNameInput.selectAll()
                                }
                            }
                            PageButton {
                                visible: page.renaming || page.deleteAsked
                                text: page.deleteAsked ? "Keep it" : "Cancel"
                                onClicked: { page.renaming = false; page.deleteAsked = false }
                            }
                            PageButton {
                                visible: !page.renaming
                                text: page.deleteAsked ? "Confirm" : "Delete"
                                ink: Theme.c("#b42318")
                                onClicked: {
                                    if (!page.deleteAsked) { page.deleteAsked = true; return }
                                    page.dashboards.deleteDash(dashRow.modelData.id)
                                    page.picked = ""
                                }
                            }
                        }
                        function rename() {
                            page.dashboards.renameDash(modelData.id, dashNameInput.text)
                            page.renaming = false
                        }
                    }
                }
            }

            // ---- Charts: the charts on this device by title ----
            Column {
                visible: page.section === "charts"
                width: parent.width
                spacing: 10
                Text {
                    visible: !!page.chartJob || !!page.core.charts.last_error
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: page.chartJob ? Theme.c("#5b6670") : Theme.c("#b42318")
                    textFormat: Text.PlainText
                    text: !page.chartJob ? page.core.charts.last_error || ""
                          : page.chartJob.kind === "remove" ? "Removing charts…"
                          : "Working on the charts…"
                }
                Note {
                    visible: (page.core.charts.on_device || []).length === 0
                    text: "No charts on this device yet. Get charts opens the chart manager, where you pick the area on the map."
                }
                Repeater {
                    model: page.chartRows
                    ListRow {
                        id: chartRow
                        required property var modelData
                        key: "chart:" + modelData.title
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 17
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: chartRow.modelData.title
                        }
                        Text {
                            width: parent.width
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            text: page.counted(chartRow.modelData.charts, "chart") + " · " + page.sizeText(chartRow.modelData.size)
                        }
                        Text {
                            visible: chartRow.isPicked && page.deleteAsked
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 15
                            font.bold: true
                            color: Theme.c("#b42318")
                            text: (chartRow.modelData.charts === 1 ? "Remove this chart" : "Remove these " + chartRow.modelData.charts + " charts")
                                  + " from this device? They can be downloaded again later."
                        }
                        Flow {
                            visible: chartRow.isPicked
                            width: parent.width
                            spacing: 8
                            PageButton {
                                visible: page.deleteAsked
                                text: "Keep them"
                                onClicked: page.deleteAsked = false
                            }
                            PageButton {
                                text: page.deleteAsked ? "Confirm" : "Remove"
                                ink: Theme.c("#b42318")
                                opacity: page.chartJob ? 0.4 : 1
                                onClicked: {
                                    if (page.chartJob) return
                                    if (!page.deleteAsked) { page.deleteAsked = true; return }
                                    page.core.chartsRemoveTitled(chartRow.modelData.title)
                                    page.picked = ""
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- Routes: loading another, or clearing it, with changes on the chart not saved asks to
    // save them first: Save (a route never saved gets a name here), Don't
    // save, or Cancel. `routePending`: what was asked for, {action: "load", id} or "clear". ----
    property var routePending: null
    function routeAct(what) {
        if (core.routeUnsaved && app.wps.length > 0) {
            routeSaveName.text = app.linkedRoute ? "" : core.routeSuggestedName
            routePending = what
        } else {
            routeDo(what)
        }
    }
    function routeDo(what) {
        routePending = null
        routeSaveName.focus = false
        app.selectedWp = -1
        if (what.action === "load") core.routeOpen(what.id)
        else core.routeClear()
        picked = ""
    }
    function routeSaveThenDo() {
        const name = routeSaveName.text.trim()
        if (!app.linkedRoute && name === "") return
        // Done in turn by the core: saved, then loaded or cleared.
        core.routeSave(-new Date().getTimezoneOffset(), app.linkedRoute ? "" : name)
        routeDo(routePending)
    }

    // ---- Import: the section's kind from the file read, ticked to add (all that can be, at first).
    // Ticked as keys, as in exporting: "route:<index in the file>", "track:..", "marker:..". ----
    readonly property var importFile: core.importFile
    readonly property bool importing: importFile.file_name !== undefined
    property var importChosen: []
    // After adding dashboards: what couldn't be (no room), shown on the list.
    property string importNote: ""
    property string importSeen: ""
    onImportFileChanged: importChoicesReset()
    // A file read before the page was made (the --import test hook) has no change to follow.
    Component.onCompleted: importChoicesReset()
    // From the file itself: `importing` may not have caught up with it yet when this runs.
    function importChoicesReset() {
        const f = core.importFile
        const seen = f.file_name !== undefined ? JSON.stringify(f) : ""
        if (seen === importSeen) return
        importSeen = seen
        if (seen !== "") importChosen = addable(f, "route").concat(addable(f, "track"), addable(f, "marker"), addable(f, "dashboard"))
    }
    // The keys of what in the file `f` can be added: routes and tracks of two points or more,
    // markers not here already.
    function addable(f, kind) {
        return (f[kind + "s"] || []).map((x, i) => kind === "dashboard" ? "dashboard:" + i
                                                   : kind === "marker" ? (x.here ? "" : "marker:" + i)
                                                   : (x.points >= 2 ? kind + ":" + i : ""))
                                    .filter(k => k !== "")
    }
    readonly property var importItems: importFile[section] || []
    readonly property var importKeys: importing ? addable(importFile, kind) : []
    readonly property var importTicked: importChosen.filter(k => importKeys.includes(k))
    function importAdd() {
        const of = what => importTicked.filter(k => k.startsWith(what + ":")).map(k => Number(k.split(":")[1]))
        // Dashboards are added by the dashboard page, which keeps the Default while it's only
        // made for this screen.
        if (section === "dashboards") {
            const r = dashboards.importDashes(of("dashboard").map(i => importFile.dashboards[i]))
            importNote = r.skipped > 0 ? "Added " + counted(r.added, "dashboard") + ". There's room for "
                                         + L.rule(page.core, "most_dashboards") + " dashboards: " + counted(r.skipped, "dashboard") + " couldn't be added."
                                       : ""
            core.importClose()
            return
        }
        core.importAdd(of("route"), of("track"), of("marker"), -new Date().getTimezoneOffset())
    }
    function importFlip(key) {
        importChosen = importChosen.includes(key) ? importChosen.filter(k => k !== key) : importChosen.concat([key])
    }

    // A line of the import list: a tick box, an icon (markers) and what it is.
    component ImportRow: Item {
        id: importRow
        property string key: ""
        property string title: ""
        property string detail: ""
        property string icon: ""
        width: parent.width
        height: Math.max(48, importRowText.implicitHeight + 12)
        opacity: enabled ? 1 : 0.5
        TickBox {
            id: importTick
            anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
            ticked: importRow.enabled && page.importChosen.includes(importRow.key)
        }
        Image {
            id: importIcon
            visible: importRow.icon !== ""
            anchors { left: importTick.right; leftMargin: 12; verticalCenter: parent.verticalCenter }
            width: visible ? 32 : 0; height: 32
            source: importRow.icon
        }
        Column {
            id: importRowText
            anchors { left: importIcon.right; leftMargin: 12; right: parent.right; verticalCenter: parent.verticalCenter }
            Text { width: parent.width; wrapMode: Text.WordWrap; font.pixelSize: 16; color: Theme.c("#1b1f24"); text: importRow.title }
            Text {
                visible: text !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 14
                color: Theme.c("#5b6670")
                textFormat: Text.PlainText
                text: importRow.detail
            }
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: if (importRow.enabled) page.importFlip(importRow.key)
        }
    }

    // ---- The list of places (no Save/Open dialog here): a button per place across the top (this
    // device, each USB drive or SD card) and where in it the list is, with Up; then its folders to
    // go into and, to import, its GPX files to tap; at the bottom, to export, the file's name and
    // Save here. Only the middle scrolls, so the buttons stay on the screen however many folders
    // there are. ----
    Rectangle {
        visible: page.placesFor !== ""
        anchors.fill: parent
        color: Theme.keep("#66000000")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.placesFor = "" }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(560, parent.width - 32)
            height: Math.min(parent.height - 32,
                             placesHead.implicitHeight + placesItems.implicitHeight + placesFoot.implicitHeight + 60)
            radius: 16
            color: Theme.c("#ffffff")
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
            Column {
                id: placesHead
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
                spacing: 10
                Text {
                    text: page.placesFor === "import" ? "Import " + page.section + " from"
                                                      : "Export " + page.counted(page.chosen.length, page.kind) + " to"
                    font.pixelSize: 22
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Flow {
                    width: parent.width
                    spacing: 8
                    Repeater {
                        model: page.places.places || []
                        Rectangle {
                            required property var modelData
                            readonly property bool chosen: page.places.open === modelData.id
                            width: Math.max(120, placeText.implicitWidth + 28)
                            height: 48
                            radius: 8
                            color: chosen ? Theme.c("#1e2a33") : Theme.c("#ffffff")
                            border.color: Theme.c("#1e2a33")
                            border.width: 1.5
                            Text {
                                id: placeText
                                anchors.centerIn: parent
                                text: page.placeName(parent.modelData)
                                font.pixelSize: 16
                                color: parent.chosen ? Theme.c("white") : Theme.c("#1b1f24")
                            }
                            TapHandler {
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: page.core.placeOpen(parent.modelData.id)
                            }
                        }
                    }
                }
                Text {
                    visible: !page.hasDrive
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                    text: "Plug in a USB drive or SD card to " + (page.placesFor === "import" ? "import from" : "export to") + " it."
                }
                Text {
                    visible: !!page.places.busy
                    font.pixelSize: 16
                    color: Theme.c("#1b1f24")
                    text: "Opening the drive…"
                }
                // A Windows drive taken out without ejecting it: files can be read, not written.
                Text {
                    visible: !!page.places.read_only && !page.places.busy
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#8a5a00")
                    text: (page.placesFor === "export" ? "Nothing can be saved to this drive. " : "This drive can be read but not written to. ")
                          + "It was taken out of a Windows computer without ejecting it first. "
                          + "To fix it, plug it into that computer, then eject it before taking it out."
                }
                Text {
                    visible: !!page.places.error
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 16
                    color: Theme.c("#b42318")
                    text: page.places.error || ""
                }
                // Where the list is, and Up (not above the place's top).
                Row {
                    visible: !page.places.busy && !!page.places.path
                    width: parent.width
                    spacing: 10
                    PageButton {
                        id: placeUp
                        visible: !!page.places.folder
                        text: "Up"
                        onClicked: page.core.placeFolder("..")
                    }
                    Text {
                        width: parent.width - (placeUp.visible ? placeUp.width + 10 : 0)
                        anchors.verticalCenter: parent.verticalCenter
                        wrapMode: Text.WrapAnywhere
                        font.pixelSize: 16
                        font.bold: true
                        color: Theme.c("#1b1f24")
                        text: page.placeWhere
                    }
                }
            }
            Flickable {
                id: placesList
                anchors { left: parent.left; right: parent.right; top: placesHead.bottom; bottom: placesFoot.top
                          leftMargin: 20; rightMargin: 20; topMargin: 10; bottomMargin: 10 }
                contentHeight: placesItems.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // Another folder starts at its top.
                property string at: page.places.path || ""
                onAtChanged: contentY = 0
                Column {
                    id: placesItems
                    width: parent.width
                    spacing: 6
                    // The folders, to go into.
                    Repeater {
                        model: page.places.busy ? [] : (page.places.folders || [])
                        Rectangle {
                            required property string modelData
                            width: placesItems.width
                            height: 52
                            radius: 8
                            color: folderTap.pressed ? Theme.c("#e6eaee") : Theme.c("#f4f6f8")
                            Text {
                                anchors { left: parent.left; leftMargin: 14; right: folderArrow.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                                elide: Text.ElideRight
                                font.pixelSize: 16
                                color: Theme.c("#1b1f24")
                                text: parent.modelData
                            }
                            Text {
                                id: folderArrow
                                anchors { right: parent.right; rightMargin: 16; verticalCenter: parent.verticalCenter }
                                font.pixelSize: 24
                                color: Theme.c("#5b6670")
                                text: "›"
                            }
                            TapHandler {
                                id: folderTap
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: page.core.placeFolder(parent.modelData)
                            }
                        }
                    }
                    // Import: the GPX files, newest first.
                    Text {
                        visible: page.placesFor === "import" && !page.places.busy && !page.places.error
                                 && !!page.places.path && page.placeFiles.length === 0
                        width: parent.width
                        topPadding: 4
                        wrapMode: Text.WordWrap
                        font.pixelSize: 16
                        color: Theme.c("#5b6670")
                        text: page.section === "dashboards" ? "There are no dashboard files in this folder."
                                                            : "There are no GPX files in this folder."
                    }
                    Repeater {
                        model: page.placesFor === "import" && !page.places.busy ? page.placeFiles : []
                        Rectangle {
                            id: fileRow
                            required property var modelData
                            width: placesItems.width
                            height: Math.max(56, fileText.implicitHeight + 16)
                            radius: 8
                            color: fileTap.pressed ? Theme.c("#e6eaee") : Theme.c("#ffffff")
                            border.color: Theme.c("#c9d0d6")
                            Column {
                                id: fileText
                                anchors { left: parent.left; right: parent.right; leftMargin: 14; rightMargin: 14; verticalCenter: parent.verticalCenter }
                                Text {
                                    width: parent.width
                                    wrapMode: Text.WrapAnywhere
                                    font.pixelSize: 16
                                    color: Theme.c("#1b1f24")
                                    textFormat: Text.PlainText
                                    text: fileRow.modelData.name
                                }
                                Text {
                                    font.pixelSize: 14
                                    color: Theme.c("#5b6670")
                                    text: page.app.pastTime(parent.parent.modelData.modified_unix) + " · "
                                          + page.sizeText(parent.parent.modelData.size_bytes)
                                }
                            }
                            TapHandler {
                                id: fileTap
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: page.placeRead(parent.modelData.path)
                            }
                        }
                    }
                }
            }
            Column {
                id: placesFoot
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 20 }
                spacing: 10
                // Export: the file's name.
                Text {
                    visible: page.placesFor === "export"
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 16
                    color: Theme.c("#1b1f24")
                    text: "As “" + page.exportName + page.fileExtension + "”, in the folder above."
                }
                Row {
                    spacing: 10
                    Rectangle {
                        readonly property bool active: !page.places.busy && !page.places.error && !!page.places.path
                                                       && !page.places.read_only
                        visible: page.placesFor === "export"
                        width: saveHereText.implicitWidth + 48
                        height: 48
                        radius: 8
                        color: Theme.c("#1e2a33")
                        opacity: active ? 1 : 0.4
                        Text {
                            id: saveHereText
                            anchors.centerIn: parent
                            text: "Save here"
                            font.pixelSize: 17
                            color: Theme.c("white")
                        }
                        TapHandler {
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: if (parent.active) page.placeExport()
                        }
                    }
                    PageButton {
                        text: "Cancel"
                        onClicked: page.placesFor = ""
                    }
                }
            }
        }
    }

    Rectangle {
        visible: page.importing
        anchors.fill: parent
        color: Theme.keep("#66000000")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.core.importClose() }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(520, parent.width - 32)
            height: Math.min(parent.height - 32, importColumn.implicitHeight + 40)
            radius: 16
            color: Theme.c("#ffffff")
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
            Flickable {
                anchors { fill: parent; margins: 20 }
                contentHeight: importColumn.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                Column {
                    id: importColumn
                    width: parent.width
                    spacing: 6
                    Text {
                        text: "Import " + page.section
                        font.pixelSize: 22
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WrapAnywhere
                        font.pixelSize: 15
                        color: Theme.c("#5b6670")
                        text: page.importFile.file_name || ""
                    }
                    Text {
                        visible: !!page.importFile.error || page.importItems.length === 0
                        width: parent.width
                        topPadding: 4
                        wrapMode: Text.WordWrap
                        font.pixelSize: 16
                        color: page.importFile.error ? Theme.c("#b42318") : Theme.c("#1b1f24")
                        text: page.importFile.error || "There are no " + page.section + " in this file."
                    }
                    TickAll {
                        visible: page.importItems.length > 1
                        text: "All " + page.section
                        keys: page.importKeys
                        ticked: page.importChosen
                        onToggled: keys => page.importChosen = page.importChosen
                            .filter(k => !page.importKeys.includes(k)).concat(keys)
                    }
                    Repeater {
                        model: page.section === "markers" || page.section === "dashboards" ? [] : page.importItems
                        ImportRow {
                            required property var modelData
                            required property int index
                            enabled: modelData.points >= 2
                            key: page.kind + ":" + index
                            title: modelData.name
                            detail: modelData.points < 2 ? "Too short to add"
                                    : page.app.nmText(modelData.length_m)
                                      + (page.section === "routes" ? " · " + modelData.points + " route points" : "")
                        }
                    }
                    Repeater {
                        model: page.section === "markers" ? page.importItems : []
                        ImportRow {
                            required property var modelData
                            required property int index
                            enabled: !modelData.here
                            key: "marker:" + index
                            icon: page.app.fileUrl(page.app.markerIcons[modelData.icon] || page.app.markerIcons["marker"])
                            title: page.app.markerName(modelData)
                            detail: modelData.here ? "Here already"
                                    : (page.app.markerName(modelData) !== page.app.markerLabel(modelData.icon)
                                       ? page.app.markerLabel(modelData.icon) + " · " : "")
                                      + page.app.positionText(modelData.lat, modelData.lon)
                        }
                    }
                    // Dashboards: each with the grid it was made on, as on the list.
                    Repeater {
                        model: page.section === "dashboards" ? page.importItems : []
                        ImportRow {
                            required property var modelData
                            required property int index
                            readonly property var made: L.rule(page.core, "made_on", { "dash": modelData })
                            key: "dashboard:" + index
                            title: modelData.name
                            detail: made ? "Built on a " + made.cols + " × " + made.rows + " grid (about a " + made.inches
                                           + "\u2033 screen) · " + page.counted(made.tiles, "tile") : ""
                        }
                    }
                    Text {
                        visible: page.section === "dashboards" && (page.importFile.dashboards_left_out || 0) > 0
                        width: parent.width
                        topPadding: 4
                        wrapMode: Text.WordWrap
                        font.pixelSize: 15
                        color: Theme.c("#8a5a00")
                        text: page.counted(page.importFile.dashboards_left_out || 0, "dashboard")
                              + " in this file couldn't be read and won't be added."
                    }
                    Row {
                        topPadding: 8
                        spacing: 10
                        Rectangle {
                            readonly property bool active: page.importTicked.length > 0
                            visible: !page.importFile.error && page.importItems.length > 0
                            width: importAddText.implicitWidth + 48
                            height: 48
                            radius: 8
                            color: Theme.c("#1e2a33")
                            opacity: active ? 1 : 0.4
                            Text {
                                id: importAddText
                                anchors.centerIn: parent
                                text: page.importTicked.length > 0 ? "Add " + page.counted(page.importTicked.length, page.kind) : "Add"
                                font.pixelSize: 17
                                color: Theme.c("white")
                            }
                            TapHandler {
                                gesturePolicy: TapHandler.ReleaseWithinBounds
                                onTapped: if (parent.active) page.importAdd()
                            }
                        }
                        PageButton {
                            text: page.importFile.error || page.importItems.length === 0 ? "Close" : "Cancel"
                            onClicked: page.core.importClose()
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        visible: !!page.routePending
        anchors.fill: parent
        color: Theme.keep("#66000000")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: { routeSaveName.focus = false; page.routePending = null } }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(480, parent.width - 32)
            height: Math.min(parent.height - 16, routeSaveColumn.implicitHeight + 40)
            radius: 16
            color: Theme.c("#ffffff")
            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
            Flickable {
                anchors { fill: parent; margins: 20 }
                contentHeight: routeSaveColumn.implicitHeight
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                Column {
                    id: routeSaveColumn
                    width: parent.width
                    spacing: 12
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        text: "Save the route on the chart?"
                        font.pixelSize: 22
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 16
                        color: Theme.c("#1b1f24")
                        text: (page.app.linkedRoute
                               ? "\u201c" + page.app.linkedRoute.name + "\u201d has changes that aren't saved."
                               : "It isn't saved yet. Save it under this name:")
                              + (page.app.linkedRoute
                                 ? (page.routePending && page.routePending.action === "load"
                                    ? " Loading another route replaces it." : " Clearing it loses them.")
                                 : "")
                    }
                    Rectangle {
                        visible: !page.app.linkedRoute
                        width: parent.width
                        height: 48
                        radius: 8
                        color: Theme.c("#ffffff")
                        border.color: routeSaveName.activeFocus ? Theme.c("#1e2a33") : Theme.c("#8c96a0")
                        TextInput {
                            id: routeSaveName
                            anchors { fill: parent; leftMargin: 12; rightMargin: 44 }
                            verticalAlignment: TextInput.AlignVCenter
                            font.pixelSize: 17
                            color: Theme.c("#1b1f24")
                            clip: true
                            selectByMouse: true
                            maximumLength: 200
                            property string doneText: "Save"
                            onAccepted: page.routeSaveThenDo()
                        }
                    }
                    Flow {
                        width: parent.width
                        spacing: 10
                        Rectangle {
                            readonly property bool active: !!page.app.linkedRoute || routeSaveName.text.trim() !== ""
                            width: routeSaveText.implicitWidth + 48
                            height: 48
                            radius: 8
                            color: Theme.c("#1e2a33")
                            opacity: active ? 1 : 0.4
                            Text { id: routeSaveText; anchors.centerIn: parent; text: "Save"; font.pixelSize: 17; color: Theme.c("white") }
                            TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: if (parent.active) page.routeSaveThenDo() }
                        }
                        PageButton {
                            height: 48
                            text: "Don't save"
                            ink: Theme.c("#b42318")
                            onClicked: page.routeDo(page.routePending)
                        }
                        PageButton {
                            height: 48
                            text: "Cancel"
                            onClicked: { routeSaveName.focus = false; page.routePending = null }
                        }
                    }
                }
            }
        }
    }
}
