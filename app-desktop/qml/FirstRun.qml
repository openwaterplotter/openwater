import QtQuick

// First run (FR-UI-008; Android's StartScreens.kt, ported for 0.5.0): what the app is and isn't,
// then, on a new install only, where the position comes from and the boat's connection, and the
// charts. Each step but the notice can be left for later. The step is the device's setting
// "app.setup_step" (1 to 3, 0 when done; main.cpp starts a new install at 1); the notice is the
// person's "app.notice_accepted", so whoever used the app before gets only that, once.
// Not ported from Android: its permissions step and its alarms step (about running off screen).
Item {
    id: setup
    required property var core
    // Hidden under benchmarks and scripted screenshots (Main.qml's window.bench / window.scripted).
    property bool hidden: false
    signal openCharts()

    readonly property var s: core.settings || {}
    readonly property bool noticeDue: core.settingsReady && s["app.notice_accepted"] !== true
    readonly property int step: core.settingsReady ? (s["app.setup_step"] || 0) : 0
    // "connect" is part of step 2: finding the boat's connections.
    property bool connecting: false
    readonly property string page: noticeDue ? "1" : connecting && step === 2 ? "connect" : String(step)
    visible: !hidden && (noticeDue || step > 0)
    z: 50
    anchors.fill: parent

    function go(to) { connecting = false; core.setSetting("app.setup_step", to) }
    function back() {
        if (connecting) connecting = false
        else if (step > 2) go(step - 1)
    }

    // ---- What the pages show: the core's connections, as the Connections page has them ----
    readonly property var entries: core.connectionList || []
    readonly property var statuses: core.connections || []
    function statusOf(id) { return statuses.find(c => c.id === id) }
    function isNetwork(e) { return e.type.endsWith("_tcp") || e.type.endsWith("_udp") || e.type === "signalk" }
    readonly property var boat: entries.filter(isNetwork)
    // ["position", "depth", "wind"] → "position, depth and wind".
    function listWords(items) {
        if (!items || items.length === 0) return ""
        if (items.length === 1) return items[0]
        return items.slice(0, -1).join(", ") + " and " + items[items.length - 1]
    }
    // What's coming in over the boat's connections; "" for nothing yet.
    readonly property string received: {
        let data = []
        for (const e of boat) {
            const st = statusOf(e.id)
            if (st && st.status === "receiving") for (const d of (st.data || [])) if (data.indexOf(d) < 0) data.push(d)
        }
        return listWords(data.length > 5 ? data.slice(0, 4).concat(["more"]) : data)
    }
    // This computer's own GPS: a USB GPS or gpsd, found by themselves (FR-GPS-006, FR-GPS-008).
    readonly property var gps: statuses.filter(c => c.kind === "usb_gps" || c.kind === "gpsd")
    readonly property var gpsReady: gps.find(c => c.status === "receiving" && (c.data || []).indexOf("position") >= 0)

    // ---- Finding the boat's connections while the connect page shows (ADR-0008 §3) ----
    readonly property var net: core.network || {}
    readonly property string here: net.wifi && net.wifi.length > 0 ? net.wifi[0] : ""
    // On the boat's Wi-Fi, or on a cable (no Wi-Fi): the network may be looked at.
    readonly property bool looking: page === "connect" && !!net.wifi && (net.trusted === true || here === "")
    onLookingChanged: looking ? core.connectionsFind() : core.connectionsFindStop()
    readonly property var find: core.finding || {}

    // Nothing underneath can be touched while it shows.
    Rectangle { anchors.fill: parent; color: Theme.keep("#cc0b1220") }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: (w) => w.accepted = true }

    Rectangle {
        id: card
        anchors.centerIn: parent
        width: Math.min(600, parent.width - 32)
        // Its parts and the space between them: 16 + top + 8, the page, 24 + buttons + 24.
        height: Math.min(parent.height - 32, 16 + top.height + 8 + body.contentHeight + 24 + buttons.height + 24)
        radius: 16
        color: Theme.c("#ffffff")

        // Back and where it is (three steps), over each step but the notice for an older install.
        // No Back to the notice: it's been accepted.
        Item {
            id: top
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
            height: setup.step > 0 ? 44 : 0
            visible: setup.step > 0
            Rectangle {
                visible: setup.page === "connect" || setup.page === "3"
                width: backLabel.implicitWidth + 28; height: 44; radius: 8
                color: Theme.c("#ffffff")
                Text { id: backLabel; anchors.centerIn: parent; text: "‹ Back"; font.pixelSize: 16; color: Theme.c("#1e2a33") }
                TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: setup.back() }
            }
            Row {
                anchors.centerIn: parent
                spacing: 8
                Repeater {
                    model: 3
                    Rectangle {
                        readonly property bool here: index + 1 === (setup.page === "connect" ? 2 : Number(setup.page))
                        width: here ? 24 : 8; height: 8; radius: 4
                        anchors.verticalCenter: parent.verticalCenter
                        color: here ? Theme.keep("#ea580c") : Theme.c("#7b8791")
                    }
                }
            }
        }

        // What the step says; scrolls where it doesn't fit.
        Flickable {
            id: body
            anchors { left: parent.left; right: parent.right; top: top.bottom; bottom: buttons.top; margins: 24; topMargin: 8 }
            contentHeight: pageLoader.height
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            Loader {
                id: pageLoader
                width: body.width
                sourceComponent: setup.page === "1" ? notice : setup.page === "2" ? position
                               : setup.page === "connect" ? connect : charts
            }
        }

        // Its buttons, always in view: the main one filled, the other outlined.
        Row {
            id: buttons
            anchors { right: parent.right; bottom: parent.bottom; margins: 24 }
            spacing: 12
            height: 52
            StartButton { id: otherButton; light: true }
            StartButton { id: mainButton }
        }
        // Which buttons each page has: [text, action] or null.
        readonly property var mainChoice: setup.page === "1" ? ["I understand", () => {
                                              core.setSetting("app.notice_accepted", true)
                                              if (setup.step === 1) setup.go(2)
                                          }]
                                        : setup.page === "2" ? (setup.later ? null : ["Continue", () => setup.go(3)])
                                        : setup.page === "connect" ? (setup.looking && setup.boat.length > 0 ? ["Continue", () => setup.connecting = false] : null)
                                        : ["Choose charts", () => { setup.go(0); setup.openCharts() }]
        readonly property var otherChoice: setup.page === "2" ? (setup.later ? ["Set up later", () => setup.go(3)] : null)
                                         : setup.page === "connect" ? (setup.looking && setup.boat.length > 0 ? null : ["Skip", () => setup.connecting = false])
                                         : setup.page === "3" ? ["Later", () => setup.go(0)] : null
        Binding { target: mainButton; property: "choice"; value: card.mainChoice }
        Binding { target: otherButton; property: "choice"; value: card.otherChoice }
    }
    // Without a GPS or a boat connection, there's no position to go on with: only Set up later.
    readonly property bool later: !gpsReady && gps.length === 0 && boat.length === 0

    // ---- The pages ----

    // 1. What the app is and isn't.
    Component {
        id: notice
        Column {
            spacing: 14
            Title { text: "Before you start" }
            Para { text: "OpenWater Chartplotter is a navigation aid, not a certified navigation system. Don't rely on it as your only means of navigation." }
            Para { text: "Charts can be out of date or wrong, and a GPS can fail or be off. Keep a lookout, and check with official charts and other sources." }
        }
    }

    // 2. Where the position comes from: a GPS on this computer, the boat, or both.
    Component {
        id: position
        Column {
            spacing: 16
            Title { text: "Find your boat" }
            StartCard {
                StartItem {
                    title: setup.gpsReady ? setup.gpsReady.label : setup.gps.length > 0 ? setup.gps[0].label : "GPS on this computer"
                    sub: setup.gpsReady ? "Ready"
                         : setup.gps.length > 0 ? "No fix yet."
                         : "None found. Plug in a USB GPS."
                    ready: !!setup.gpsReady
                }
            }
            StartCard {
                StartItem {
                    title: "Your boat"
                    sub: setup.received !== "" ? "Connected: " + setup.received + "."
                         : setup.boat.length > 0 ? "Added. No data yet."
                         : "Instruments, AIS and GPS from your boat's network."
                    ready: setup.received !== ""
                }
                StartButton {
                    width: parent.width
                    light: !setup.later
                    choice: ["Find connections", () => setup.connecting = true]
                }
            }
            Note { text: "Use either or both. Change them in Settings, Connections." }
        }
    }

    // Connecting to the boat: its Wi-Fi first, then what's found on it.
    Component {
        id: connect
        Column {
            spacing: 16
            Title { text: "Connect to your boat" }
            // On a Wi-Fi that isn't known to be the boat's: ask.
            StartCard {
                visible: !!setup.net.wifi && setup.here !== "" && setup.net.trusted !== true
                StartItem { title: setup.here; sub: "Current Wi-Fi" }
                Text { width: parent.width; wrapMode: Text.WordWrap; text: "Is this your boat's Wi-Fi?"; font.pixelSize: 18; font.bold: true; color: Theme.c("#1b1f24") }
                Row {
                    spacing: 12
                    StartButton {
                        light: true
                        choice: ["No", () => { core.setSetting("connections.boat_wifi_asked", true); setup.connecting = false }]
                    }
                    StartButton { choice: ["Yes", () => core.boatWifiTrust()] }
                }
            }
            Note {
                visible: !!setup.net.wifi && setup.here !== "" && setup.net.trusted !== true
                text: "Boat data is only accepted on your boat's Wi-Fi, never on a marina's."
            }
            // On it (or a cable): what's set up, and what's found, each with its own Add.
            StartCard {
                visible: setup.looking && (setup.boat.length > 0 || (setup.find.found || []).length > 0)
                Repeater {
                    model: setup.looking ? setup.boat : []
                    StartItem {
                        required property var modelData
                        readonly property var st: setup.statusOf(modelData.id)
                        title: modelData.name || (st ? st.label : "") || modelData.host || "Connection"
                        sub: !st ? "Connecting…" : st.status === "receiving" ? "Connected" : st.status === "silent" ? "Connected, but no data" : (st.last_error || "Connecting…")
                        ready: !!st && st.status === "receiving"
                    }
                }
                Repeater {
                    model: setup.looking ? (setup.find.found || []) : []
                    StartItem {
                        required property var modelData
                        readonly property var f: modelData
                        readonly property bool thisComputer: f.host === "localhost" || f.host === "127.0.0.1"
                        title: f.kind === "signalk" ? "Signal K server" : f.kind === "nmea2000" || f.nmea2000 ? "NMEA 2000 gateway" : "NMEA 0183 gateway"
                        sub: (thisComputer ? "On this computer" : f.name ? "On " + f.name + " (" + f.host + ")" : "At " + f.host) + ", port " + f.port
                        add: true
                        onAdded: {
                            if (f.kind === "signalk") core.connectionAdd(f.host, f.port, f.name, "signalk")
                            else core.connectionAdd(f.host, f.port, "", f.kind === "nmea2000" || f.nmea2000 ? "nmea2000" : "")
                        }
                    }
                }
            }
            Note {
                visible: setup.looking
                text: setup.find.active === true ? ((setup.find.found || []).length === 0 ? "Looking on your boat network…" : "Still looking…")
                    : (setup.find.found || []).length === 0 && setup.boat.length === 0
                      ? "Nothing found. Check the gateway or server is on and on this network, or add it by address in Settings, Connections."
                      : ""
            }
            Text {
                visible: setup.looking && setup.received !== ""
                width: parent.width; wrapMode: Text.WordWrap
                text: "Connected: " + setup.received + "."
                font.pixelSize: 18; font.bold: true; color: Theme.c("#1b1f24")
            }
            StartButton {
                visible: setup.looking && setup.find.active !== true
                light: true
                choice: ["Look again", () => core.connectionsFind()]
            }
        }
    }

    // 3. Charts.
    Component {
        id: charts
        Column {
            spacing: 16
            Title { text: "Get your charts" }
            // A chart with a route and the boat: water, land, the route to a point, the arrow.
            // Not on a short screen (the Pi's 7"), as on a phone on its side: the words come first.
            Canvas {
                visible: setup.height >= 600
                width: parent.width
                height: visible ? width * 150 / 348 : 0
                onPaint: {
                    const ctx = getContext("2d")
                    const u = width / 348
                    ctx.reset()
                    ctx.fillStyle = Theme.keep("#cfe2f1")
                    ctx.fillRect(0, 0, width, height)
                    ctx.fillStyle = Theme.keep("#e4d5a3")
                    ctx.beginPath()
                    ctx.moveTo(250 * u, 0)
                    ctx.bezierCurveTo(232 * u, 50 * u, 292 * u, 84 * u, 268 * u, 150 * u)
                    ctx.lineTo(348 * u, 150 * u); ctx.lineTo(348 * u, 0); ctx.closePath(); ctx.fill()
                    ctx.strokeStyle = Theme.keep("#1d4ed8"); ctx.lineWidth = 5 * u; ctx.lineCap = "round"
                    ctx.beginPath(); ctx.moveTo(40 * u, 120 * u); ctx.lineTo(120 * u, 62 * u); ctx.lineTo(206 * u, 92 * u); ctx.stroke()
                    ctx.fillStyle = Theme.keep("#ffffff"); ctx.lineWidth = 4 * u
                    ctx.beginPath(); ctx.arc(206 * u, 92 * u, 9 * u, 0, 2 * Math.PI); ctx.fill(); ctx.stroke()
                    // The boat's arrow, its bow at (120, 36), 44 long.
                    const x = 120, y = 36, h = 44
                    ctx.beginPath()
                    ctx.moveTo(x * u, y * u); ctx.lineTo((x + h * 0.36) * u, (y + h) * u)
                    ctx.lineTo(x * u, (y + h * 0.77) * u); ctx.lineTo((x - h * 0.36) * u, (y + h) * u); ctx.closePath()
                    ctx.fillStyle = Theme.keep("#e0201b"); ctx.fill()
                    ctx.strokeStyle = Theme.keep("#ffffff"); ctx.lineWidth = 3 * u; ctx.lineJoin = "round"; ctx.stroke()
                }
            }
            Para { text: "NOAA charts are free and work offline once downloaded." }
        }
    }

    // ---- Parts ----
    component Title: Text {
        width: parent ? parent.width : 0
        wrapMode: Text.WordWrap
        font.pixelSize: 24
        font.bold: true
        color: Theme.c("#1b1f24")
    }
    component Para: Text {
        width: parent ? parent.width : 0
        wrapMode: Text.WordWrap
        lineHeight: 1.25
        font.pixelSize: 17
        color: Theme.c("#1b1f24")
    }
    // A bordered card holding items and buttons.
    component StartCard: Rectangle {
        default property alias content: cardColumn.data
        width: parent ? parent.width : 0
        height: cardColumn.implicitHeight + 32
        radius: 14
        color: Theme.c("#ffffff")
        border.color: Theme.c("#c3cbd2")
        border.width: 1.5
        Column {
            id: cardColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 16 }
            spacing: 12
        }
    }
    // A title, a line under it, and at the end a tick (ready) or an Add button.
    component StartItem: Item {
        id: item
        property string title: ""
        property string sub: ""
        property bool ready: false
        property bool add: false
        signal added()
        width: parent ? parent.width : 0
        height: Math.max(44, words.implicitHeight)
        Column {
            id: words
            anchors { left: parent.left; right: end.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
            spacing: 2
            Text { width: parent.width; wrapMode: Text.WordWrap; text: item.title; font.pixelSize: 17; font.bold: true; color: Theme.c("#1b1f24") }
            Text { width: parent.width; wrapMode: Text.WordWrap; visible: item.sub !== ""; text: item.sub; font.pixelSize: 15; color: Theme.c("#5b6670") }
        }
        Item {
            id: end
            anchors { right: parent.right; verticalCenter: parent.verticalCenter }
            width: item.add ? addButton.width : item.ready ? 28 : 0
            height: 44
            Rectangle {
                visible: item.ready && !item.add
                anchors.centerIn: parent
                width: 28; height: 28; radius: 14
                color: Theme.keep("#2f9e44")
                Text { anchors.centerIn: parent; text: "✓"; font.pixelSize: 17; font.bold: true; color: Theme.keep("#ffffff") }
            }
            StartButton {
                id: addButton
                visible: item.add
                anchors.verticalCenter: parent.verticalCenter
                choice: ["Add", () => item.added()]
            }
        }
    }
    // A button from a [text, action] pair; hidden without one. `light`: outlined, the lesser choice.
    component StartButton: AppButton {
        property var choice: null
        property bool light: false
        visible: !!choice
        width: Math.max(96, labelWidth + 40)
        height: 52
        radius: 10
        text: choice ? choice[0] : ""
        font.pixelSize: 18
        font.bold: true
        fill: light ? Theme.c("#ffffff") : Theme.keep("#1d4ed8")
        ink: Theme.keep("#1d4ed8")
        frame: light ? 2 : 0
        textColor: light ? Theme.keep("#1d4ed8") : Theme.keep("#ffffff")
        onClicked: if (choice) choice[1]()
    }
}
