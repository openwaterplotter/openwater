// The chart manager (FR-ACQ-013): which charts cover an area, which are on this device, and
// a button to get the rest.
//
// The area follows the map: zoomed out so that 100 × 100 nm or more is in
// view, it's a 100 × 100 nm box in the middle of the visible map, and the user pans the map
// to put a different place under it; zoomed in further, it's simply everything visible, so
// zooming in offers fewer charts. Nothing to drag or resize. On the map, charts on this device
// are outlined in one colour and those not downloaded yet shaded grey.
//
// Everything is done from the map: the action bar at the bottom says what's here and has Get
// (or Update, or Stop). The list is extra, behind "List": a panel on the right in landscape, a
// sheet over the lower part in portrait. It has the details, "Check now", "Update all" and
// "Remove these charts". There is one way out: Home in the rail (Settings stays lit while this
// is open); the list has no close button of its own.
//
// All the work happens in the core (chart_manager.rs); this only shows its state and sends
// commands (hard rule 4).
import QtQuick
import "Mercator.js" as M
import MapLibre 4.0

Item {
    id: manager

    required property var map
    required property var core
    property bool opened: false
    // The list (panel or sheet) is shown.
    property bool listOpen: false
    // Where the list is over the map (empty when it isn't): the map takes no touches there
    // (Main.qml, mapTouch). A MouseArea on the list isn't enough: the map's DragHandler takes
    // a drag over from the list's scrolling, and the list panned the map.
    readonly property rect listRect: opened && listOpen ? Qt.rect(panel.x, panel.y, panel.width, panel.height)
                                                       : Qt.rect(0, 0, 0, 0)
    // The box is in the middle of the map the list leaves visible: as the list opens or closes,
    // move the map with it, so the box stays over the same place (it would jump
    // aside, onto an area without charts).
    onListOpenChanged: {
        if (!opened) return
        const dx = sideList ? panel.width / 2 : 0
        const dy = sideList ? 0 : panel.height / 2
        map.pan(listOpen ? Qt.point(-dx, -dy) : Qt.point(dx, dy))
    }
    // Landscape: the list is a panel on the right; portrait: a sheet over the lower part.
    readonly property bool sideList: width >= height

    readonly property var cs: core.charts
    readonly property bool busy: !!cs.job

    // Colours. "On this device" vs "not downloaded" are the two the map shows.
    readonly property color installedColour: Theme.c("#2b8a3e")
    readonly property color unavailableColour: Theme.c("#8c96a0")
    readonly property color panelColour: Theme.c("#ffffff")
    readonly property color textColour: Theme.c("#1b1f24")
    readonly property color dimTextColour: Theme.c("#5b6670")
    readonly property color accentColour: Theme.keep("#ea580c")
    readonly property color dangerColour: Theme.c("#b42318")
    readonly property color lineColour: Theme.c("#22000000")

    // ---- Opening and closing (Main.qml: page "charts") ----

    function open() {
        opened = true
        confirmRemove = false
    }
    function close() {
        sendArea()
        opened = false
        listOpen = false
        confirmRemove = false
    }

    // ---- Web Mercator (Mercator.js) ----
    // The map is turned north up while this is open (Main.qml), so screen x/y are east/south.
    // Screen position of [lon, lat] on the map item, and back.
    function toScreen(lon, lat) {
        const w = M.worldSize(map.zoomLevel)
        return Qt.point(map.width / 2 + (M.mercX(lon) - M.mercX(map.coordinate[1])) * w,
                        map.height / 2 + (M.mercY(lat) - M.mercY(map.coordinate[0])) * w)
    }
    function toLonLat(x, y) {
        const w = M.worldSize(map.zoomLevel)
        return [M.lonOf(M.mercX(map.coordinate[1]) + (x - map.width / 2) / w),
                M.latOf(M.mercY(map.coordinate[0]) + (y - map.height / 2) / w)]
    }

    // ---- The area ----

    // The box's size when zoomed out.
    readonly property real boxNm: 100
    // The part of the map the user sees: not under the list, nor under the action bar.
    readonly property rect visibleRect: Qt.rect(0, 0,
        width - (listOpen && sideList ? panel.width : 0),
        height - actionBar.height - 24 - (listOpen && !sideList ? panel.height : 0))
    // [west, south, east, north] of it, and its size in nautical miles (a minute of latitude
    // is a nautical mile; longitude shrinks with the cosine of the latitude).
    readonly property var visibleArea: {
        const r = visibleRect
        const nw = toLonLat(r.x, r.y)
        const se = toLonLat(r.x + r.width, r.y + r.height)
        return [nw[0], se[1], se[0], nw[1]]
    }
    readonly property real visibleEwNm: (visibleArea[2] - visibleArea[0]) * 60
                                       * Math.cos((visibleArea[1] + visibleArea[3]) / 2 * Math.PI / 180)
    readonly property real visibleNsNm: (visibleArea[3] - visibleArea[1]) * 60
    // Zoomed out enough for the whole box: the box; else what's visible.
    readonly property bool boxed: visibleEwNm >= boxNm && visibleNsNm >= boxNm
    readonly property var shownArea: {
        if (!opened) return null
        let a = visibleArea
        if (boxed) {
            const r = visibleRect
            const c = toLonLat(r.x + r.width / 2, r.y + r.height / 2)
            const halfLat = boxNm / 2 / 60
            const halfLon = boxNm / 2 / 60 / Math.max(0.01, Math.cos(c[1] * Math.PI / 180))
            a = [c[0] - halfLon, c[1] - halfLat, c[0] + halfLon, c[1] + halfLat]
        }
        // Kept on the globe: the core takes nothing else.
        return [Math.max(-180, a[0]), Math.max(-85, a[1]), Math.min(180, a[2]), Math.min(85, a[3])]
    }
    function areaText() {
        return boxed ? "In the 100 × 100 nm box" : "On the screen"
    }

    // The core works out the area's charts when the map has stopped for half a second, not at
    // every step of a pan.
    property var sentArea: null
    onShownAreaChanged: if (shownArea) sendTimer.restart()
    Timer {
        id: sendTimer
        interval: 500
        onTriggered: manager.sendArea()
    }
    function sendArea() {
        sendTimer.stop()
        const a = shownArea
        if (a && JSON.stringify(a) !== JSON.stringify(sentArea)) {
            sentArea = a
            confirmRemove = false
            core.chartsSetArea(a[0], a[1], a[2], a[3])
        }
    }

    // The box, while zoomed out.
    readonly property point nw: shownArea ? toScreen(shownArea[0], shownArea[3]) : Qt.point(0, 0)
    readonly property point se: shownArea ? toScreen(shownArea[2], shownArea[1]) : Qt.point(0, 0)
    Rectangle {
        visible: manager.opened && manager.boxed
        x: manager.nw.x
        y: manager.nw.y
        width: manager.se.x - manager.nw.x
        height: manager.se.y - manager.nw.y
        color: "transparent"
        border.color: manager.accentColour
        border.width: 3
    }

    // ---- Chart outlines on the map, from the core's coverage GeoJSON ----
    SourceParameter {
        id: coverageSource
        styleId: "chart-coverage"
        type: "geojson"
        property string data: manager.core.chartsCoverage
    }
    LayerParameter {
        id: coverageFill
        styleId: "chart-coverage-fill"
        type: "fill"
        property string source: "chart-coverage"
        // Only charts not downloaded are shaded: installed ones overlap a lot (a harbour grid
        // over an approach over a coastal chart) and stacked shading would tint everything.
        paint: ({ "fill-color": manager.unavailableColour.toString(),
                  "fill-opacity": ["case", ["get", "installed"], 0, 0.15] })
    }
    LayerParameter {
        id: coverageLine
        styleId: "chart-coverage-line"
        type: "line"
        property string source: "chart-coverage"
        paint: ({ "line-color": ["case", ["get", "installed"], manager.installedColour.toString(),
                                 manager.unavailableColour.toString()],
                  "line-width": ["case", ["get", "installed"], 2, 1.2] })
    }
    // Shown only while the manager is open.
    onOpenedChanged: {
        for (const p of [coverageSource, coverageFill, coverageLine]) {
            if (opened) map.addStyleParameter(p)
            else map.removeStyleParameter(p)
        }
    }

    // ---- Words ----

    function sizeText(bytes) {
        const mb = bytes / 1e6
        if (mb < 0.1) return "under 0.1 MB"
        return (mb < 10 ? mb.toFixed(1) : Math.round(mb)) + " MB"
    }
    function chartsText(n) { return n === 1 ? "1 chart" : n + " charts" }
    function statusText(status) {
        return status === "current" ? "On this device"
             : status === "missing" ? "Not downloaded"
             : status === "update" ? "Update available"
             : "Withdrawn: don't rely on it"
    }
    function statusColour(status) {
        return status === "current" ? installedColour
             : status === "missing" ? dimTextColour
             : status === "update" ? Theme.c("#b7791f")
             : Theme.c("#b42318")
    }
    function indicatorColour(indicator) {
        return indicator === "green" ? Theme.keep("#2f9e44") : indicator === "yellow" ? Theme.keep("#e0a100") : Theme.keep("#d92d20")
    }
    function jobText(job) {
        if (!job) return ""
        if (job.phase === "checking") return "Checking NOAA for new charts…"
        // Building: how far, from the core's steps (roadmap 2b: 398 charts took minutes).
        const pct = job.bytes_total > 0 ? " " + Math.floor(100 * job.bytes_done / job.bytes_total) + "%" : ""
        if (job.kind === "upgrade") return "Updating your charts to show more detail…" + pct
        if (job.kind === "remove" && job.phase !== "building") return "Removing charts…"
        if (job.phase === "building") return "Preparing the charts for the map…" + pct
        const n = (job.done + 1) + " of " + job.total
        return (job.phase === "installing" ? "Installing " : "Downloading ") + job.current + " (" + n + ")"
    }
    // Until NOAA's list has been downloaded once, no charts in the area means not known yet.
    readonly property string notChecked: "Not checked for charts yet. Check now needs the internet."
    // The action bar's line: what's here, in plain words.
    function hereText() {
        if (busy) return jobText(cs.job)
        if (cs.get_count > 0) {
            const what = cs.updates > 0 && cs.updates === cs.get_count
                ? (cs.updates === 1 ? "1 update" : cs.updates + " updates") : chartsText(cs.get_count) + " to get"
            return what + " · " + sizeText(cs.get_size)
        }
        if (!cs.groups || cs.groups.length === 0) return cs.listed ? "No charts here: NOAA charts cover US waters" : notChecked
        return "All charts here are on this device"
    }

    // ---- Buttons ----

    component PanelButton: AppButton {
        property bool primary: false
        property bool danger: false
        readonly property color tone: danger ? manager.dangerColour : manager.accentColour
        implicitWidth: labelWidth + 32
        opacity: 1
        fill: !enabled ? Theme.c("#e4e8eb") : primary ? tone : "transparent"
        ink: primary || !enabled ? "transparent" : tone
        frame: 2
        textColor: !enabled ? manager.dimTextColour : primary ? Theme.keep("white") : tone
        font.bold: true
    }

    // ---- The action bar: everything from the map ----
    Rectangle {
        id: actionBar
        visible: manager.opened
        // Over the visible map, above the sheet in portrait.
        readonly property real room: manager.width - (manager.listOpen && manager.sideList ? panel.width : 0)
        x: (room - width) / 2
        y: manager.height - height - 12 - (manager.listOpen && !manager.sideList ? panel.height : 0)
        width: Math.min(680, room - 24)
        height: barContent.implicitHeight + 20
        radius: 12
        color: manager.panelColour
        border.color: manager.lineColour

        // The bar takes the touches over it, so they don't move the map underneath.
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: (wheel) => wheel.accepted = true }

        // Narrow: the words above the buttons; wide: beside them.
        readonly property bool stacked: width < 520
        Grid {
            id: barContent
            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 12 }
            columns: actionBar.stacked ? 1 : 2
            columnSpacing: 12
            rowSpacing: 8
            verticalItemAlignment: Grid.AlignVCenter

            Column {
                width: actionBar.stacked ? barContent.width : barContent.width - barButtons.width - 12
                spacing: 4
                Text {
                    width: parent.width
                    elide: Text.ElideRight
                    text: manager.hereText()
                    font.pixelSize: 16
                    font.bold: true
                    color: manager.textColour
                }
                // While a job runs: how far.
                Rectangle {
                    visible: manager.busy
                    width: parent.width
                    height: 6
                    radius: 3
                    color: Theme.c("#e4e8eb")
                    Rectangle {
                        readonly property var job: manager.cs.job
                        width: job && job.bytes_total > 0 ? parent.width * Math.min(1, job.bytes_done / job.bytes_total)
                                                          : parent.width * 0.05
                        height: parent.height
                        radius: 3
                        color: manager.accentColour
                    }
                }
                Text {
                    width: parent.width
                    elide: Text.ElideRight
                    visible: !manager.busy
                    text: manager.cs.last_error ? manager.cs.last_error
                        : manager.areaText() + (manager.boxed ? ". Move the map to move the box; zoom in for less." : ". Zoom out for more.")
                    font.pixelSize: 13
                    color: manager.cs.last_error ? Theme.c("#d92d20") : manager.dimTextColour
                }
            }
            Row {
                id: barButtons
                spacing: 8
                PanelButton {
                    text: manager.listOpen ? "Hide list" : "List"
                    onClicked: manager.listOpen = !manager.listOpen
                }
                PanelButton {
                    primary: true
                    visible: manager.busy || manager.cs.get_count > 0
                    text: manager.busy ? "Stop"
                        : manager.cs.updates > 0 && manager.cs.updates === manager.cs.get_count ? "Update" : "Get"
                    onClicked: {
                        if (manager.busy) {
                            manager.core.chartsCancel()
                        } else {
                            manager.sendArea()  // the area as it is now, even mid-pause
                            manager.core.chartsGet()
                        }
                    }
                }
            }
        }
    }

    // ---- The list: details, Check now, Update all, Remove ----
    property bool confirmRemove: false
    Rectangle {
        id: panel
        visible: manager.opened && manager.listOpen
        x: manager.sideList ? manager.width - width : 0
        y: manager.sideList ? 0 : manager.height - height
        width: manager.sideList ? Math.min(420, Math.max(300, manager.width * 0.38)) : manager.width
        height: manager.sideList ? manager.height : Math.round(manager.height * 0.5)
        color: manager.panelColour
        radius: manager.sideList ? 0 : 12

        // The panel takes the touches over it, so they don't move the map underneath.
        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.AllButtons
            onWheel: (wheel) => wheel.accepted = true
        }

        Column {
            id: top
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
            spacing: 10

            Text {
                text: "Charts"
                font.pixelSize: 22
                font.bold: true
                color: manager.textColour
            }
            // How the charts are (FR-CUR-003), with "Check now" beside it.
            Item {
                width: parent.width
                height: Math.max(checkButton.height, statusText.implicitHeight)
                Rectangle {
                    id: statusDot
                    anchors.verticalCenter: parent.verticalCenter
                    width: 14; height: 14; radius: 7
                    color: manager.indicatorColour(manager.cs.indicator)
                }
                Text {
                    id: statusText
                    anchors { left: statusDot.right; leftMargin: 8; right: checkButton.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                    wrapMode: Text.WordWrap
                    text: manager.cs.indicator_text || ""
                    font.pixelSize: 15
                    color: manager.textColour
                }
                PanelButton {
                    id: checkButton
                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                    implicitHeight: 40
                    enabled: !manager.busy
                    text: "Check now"
                    onClicked: manager.core.chartsRefresh()
                }
            }
            // Updates for charts anywhere, not only here (FR-CUR-004).
            PanelButton {
                visible: manager.cs.action === "update" && !manager.busy
                width: parent.width
                text: "Update all charts"
                onClicked: manager.core.chartsUpdateAll()
            }
            // Legend for the outlines on the map.
            Row {
                spacing: 16
                Repeater {
                    model: [{ "text": "On this device", "installed": true }, { "text": "Not downloaded", "installed": false }]
                    Row {
                        required property var modelData
                        spacing: 6
                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 18; height: 12
                            color: parent.modelData.installed ? "transparent"
                                 : Qt.rgba(manager.unavailableColour.r, manager.unavailableColour.g, manager.unavailableColour.b, 0.3)
                            border.width: 2
                            border.color: parent.modelData.installed ? manager.installedColour : manager.unavailableColour
                        }
                        Text { text: parent.modelData.text; font.pixelSize: 13; color: manager.dimTextColour }
                    }
                }
            }
            Rectangle { width: parent.width; height: 1; color: manager.lineColour }
        }

        // The area's charts, by purpose (overview first), grouped by title.
        Flickable {
            id: list
            anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: bottom.top; margins: 16 }
            anchors.topMargin: 4
            clip: true
            contentHeight: groups.implicitHeight
            boundsBehavior: Flickable.StopAtBounds

            Column {
                id: groups
                width: parent.width
                spacing: 12

                Text {
                    visible: !manager.cs.groups || manager.cs.groups.length === 0
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: manager.dimTextColour
                    text: manager.cs.listed ? "No charts here. NOAA charts cover US waters." : manager.notChecked
                }
                Repeater {
                    model: manager.cs.groups || []
                    Column {
                        id: group
                        required property var modelData
                        width: groups.width
                        spacing: 6
                        Text {
                            text: group.modelData.purpose
                            font.pixelSize: 13
                            font.bold: true
                            font.capitalization: Font.AllUppercase
                            color: manager.dimTextColour
                        }
                        Repeater {
                            model: group.modelData.entries
                            Item {
                                id: entry
                                required property var modelData
                                width: group.width
                                height: 44
                                Column {
                                    anchors { left: parent.left; right: status.left; rightMargin: 8; verticalCenter: parent.verticalCenter }
                                    Text {
                                        width: parent.width
                                        elide: Text.ElideRight
                                        text: entry.modelData.title
                                        font.pixelSize: 15
                                        color: manager.textColour
                                    }
                                    Text {
                                        text: manager.chartsText(entry.modelData.charts)
                                              + (entry.modelData.get_size > 0 ? " · " + manager.sizeText(entry.modelData.get_size) : "")
                                        font.pixelSize: 12
                                        color: manager.dimTextColour
                                    }
                                }
                                Text {
                                    id: status
                                    anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                                    text: manager.statusText(entry.modelData.status)
                                    font.pixelSize: 13
                                    font.bold: entry.modelData.status !== "missing"
                                    color: manager.statusColour(entry.modelData.status)
                                }
                            }
                        }
                    }
                }
            }
        }

        // Freeing space: one button for the charts here (precise choices
        // aren't needed), asked once more before anything goes; and the totals.
        Column {
            id: bottom
            anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: 16 }
            spacing: 8

            Rectangle { width: parent.width; height: 1; color: manager.lineColour }
            PanelButton {
                visible: !manager.confirmRemove
                width: parent.width
                danger: true
                enabled: !manager.busy && manager.cs.remove_count > 0
                text: manager.cs.remove_count > 0
                      ? "Remove " + manager.chartsText(manager.cs.remove_count) + " here (" + manager.sizeText(manager.cs.remove_size) + ")"
                      : "No charts here to remove"
                onClicked: manager.confirmRemove = true
            }
            Column {
                visible: manager.confirmRemove
                width: parent.width
                spacing: 8
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    text: "Remove " + manager.chartsText(manager.cs.remove_count || 0) + " from this device? "
                          + "They can be downloaded again later."
                    font.pixelSize: 15
                    color: manager.textColour
                }
                Row {
                    spacing: 8
                    PanelButton { text: "Cancel"; onClicked: manager.confirmRemove = false }
                    PanelButton {
                        primary: true
                        danger: true
                        text: "Remove"
                        onClicked: {
                            manager.confirmRemove = false
                            manager.sendArea()
                            manager.core.chartsRemoveArea()
                        }
                    }
                }
            }
            Text {
                width: parent.width
                elide: Text.ElideRight
                text: manager.chartsText(manager.cs.installed_count || 0) + " on this device, "
                      + manager.sizeText(manager.cs.installed_size || 0)
                font.pixelSize: 13
                color: manager.dimTextColour
            }
        }
    }
}
