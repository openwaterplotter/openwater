// Settings (docs/09 §9.3, ADR-0006): sections by task, not by internals. The controls come
// from the core's registry (core.settingsSchema): a −/+ stepper for a number, buttons for a
// choice, a switch for on/off. This file only adds the words. Changes apply at once and are
// saved; there is no OK or Cancel (principle 8). Each section ends with its own Advanced.
import QtQuick
import QtQuick.Effects

Rectangle {
    id: page

    required property var core
    // The window: unit formatting and stepping (lengthText, stepLength, ...).
    required property var app
    signal openCharts()

    color: Theme.c("#f4f6f8")
    property string section: "boat"

    // Wi-Fi only where the app can set it up (FR-UI-011): the core says so. A bool, so the
    // section list isn't rebuilt at every refresh of the network list.
    readonly property bool hasWifi: !!(core.wifi && core.wifi.device)
    readonly property bool hasTimeZone: !!(core.timeZone && core.timeZone.zone)
    readonly property var sections: [
        { "id": "boat", "title": "Boat", "prefix": "boat." },
        // Its own page below (ADR-0008), not generic setting rows.
        { "id": "connections", "title": "Connections", "prefix": "" }
    ].concat(hasWifi ? [{ "id": "wifi", "title": "Wi-Fi", "prefix": "" }] : [])
     .concat(hasTimeZone ? [{ "id": "time", "title": "Time zone", "prefix": "" }] : []).concat([
        { "id": "display", "title": "Display", "prefix": "display." },
        { "id": "units", "title": "Units", "prefix": "units." },
        { "id": "alarms", "title": "Alarms", "prefix": "alarms." },
        { "id": "charts", "title": "Charts", "prefix": "charts." },
        { "id": "about", "title": "About", "prefix": "" }
    ])
    readonly property var current: sections.find(s => s.id === section) || sections[0]

    // Words for each setting (the core has only keys) and for choice values.
    readonly property var words: ({
        "boat.safety_depth": { "title": "Safety depth",
            "help": "Water shallower than this is marked on the chart. Your draft plus a safety margin." },
        "boat.mast_height": { "title": "Mast height", "zero": "Not set",
            "help": "From the water to the top of your mast, antenna and light included. Bridges and power lines without 3 ft (1 m) to spare are warned about. Not set: no such warnings." },
        "boat.cruise_speed": { "title": "Average speed",
            "help": "Your boat's usual speed. Only used to estimate the time of a route before you follow it; it isn't measured. Once you follow a route, your actual speed is used." },
        "boat.fuel_per_hour": { "title": "Fuel burned per hour", "zero": "Not set",
            "help": "What your boat burns an hour at that speed. Only used to estimate the fuel for a route; it isn't measured. Not set: no fuel estimate is shown." },
        "boat.look_ahead": { "title": "Dangers ahead",
            "help": "While you're moving, watches the water ahead along your course for rocks, wrecks, water shallower than your safety depth, and bridges and power lines too low for your mast, at any zoom. At 4 knots or slower, as in a harbor, land, piers and other structures you can see aren't warned of. It doesn't replace a lookout." },
        "boat.look_ahead_minutes": { "title": "Look ahead", "dependsOn": "boat.look_ahead",
            "help": "How far ahead to watch, in minutes at your speed." },
        "boat.track_spacing": { "title": "Track point spacing",
            "help": "A recorded track gets a point each time your boat has moved this far. Closer gives a finer track and bigger files." },
        "boat.look_ahead_width": { "title": "Watch width", "dependsOn": "boat.look_ahead",
            "help": "How far either side of your course line." },
        "alarms.ships": { "title": "Ships passing close",
            "help": "While you're moving, warns when a ship sending AIS will pass close, if both of you hold your course and speed." },
        "alarms.beacons": { "title": "Rescue beacons",
            "help": "Warns whenever a rescue beacon is heard by AIS: MOB devices, SARTs and EPIRBs, moving or not. A beacon being tested isn't warned of." },
        "alarms.ships_distance": { "title": "Closer than", "dependsOn": "alarms.ships",
            "help": "How close a ship may pass before you're warned." },
        "alarms.ships_minutes": { "title": "Within", "dependsOn": "alarms.ships",
            "help": "How far ahead to look, in minutes." },
        "alarms.sound": { "title": "Sound on this screen",
            "help": "Off: alarms still show, without sound. Useful for a second screen in the cabin." },
        "units.depth": { "title": "Depth", "help": "Soundings, contours and the safety depth. With fathoms, the safety depth and your mast are in feet." },
        "units.fuel": { "title": "Fuel", "help": "Fuel estimates and the fuel burned per hour." },
        "units.temperature": { "title": "Temperature",
            "help": "Water, air, engine and cabin temperatures on the dashboard. Oil and other engine pressures go with it: psi with Fahrenheit, bar with Celsius." },
        "units.pressure": { "title": "Air pressure",
            "help": "The barometer on the dashboard. An hPa is the same as a millibar. Until you choose, it's inHg with Fahrenheit and hPa with Celsius." },
        "units.time": { "title": "Time of day",
            "help": "How times are written everywhere: the clock, sunrise and sunset, tides, the timeline, arrival times. \"Like this device\" follows its regional settings." },
        "units.speed": { "title": "Speed and distance",
            "help": "Knots go with nautical miles, mph with miles, km/h with kilometers." },
        "display.palette": { "title": "Colors",
            "help": "Day for sunlight. Dusk and Night are dark, so the screen doesn't dazzle; Night is dim and red, to keep your night vision." },
        "display.brightness": { "title": "Brightness", "help": "Of this screen. Lower it at night." },
        "display.keep_screen_on": { "title": "Keep the screen on",
            "help": "While the chart or a dashboard is in front, as when watching a video. Behind other windows, the screen turns off and locks as usual." },
        "display.zoom_buttons": { "title": "Zoom buttons",
            "help": "The + and − on the chart. The mouse wheel and two fingers zoom too." },
        "display.time_return_minutes": { "title": "Return to now",
            "help": "The time slider goes back to now after this long without a touch." },
        "display.show_zoom": { "title": "Show the zoom level",
            "help": "In the corner of the chart, e.g. \"Zoom 12.4\". Useful when reporting a problem with the chart." }
    })
    readonly property var choiceWords: ({
        "metres": "Meters", "feet": "Feet", "fathoms": "Fathoms",
        "knots": "Knots", "kmh": "km/h", "mph": "mph",
        "gallons": "Gallons", "liters": "Liters",
        "fahrenheit": "Fahrenheit (°F)", "celsius": "Celsius (°C)",
        "hpa": "hPa", "inhg": "inHg", "mmhg": "mmHg",
        "device": "Like this device", "24h": "24-hour (14:30)", "12h": "12-hour (2:30 PM)",
        "day": "Day", "dusk": "Dusk", "night": "Night"
    })

    // ---- About: diagnostics for bug reports. Refreshed every second while About is open, not
    // bound to the map and the state (that would run at every frame of a pan). ----
    readonly property bool diagnosticsOn: visible && section === "about"
    onDiagnosticsOnChanged: {
        core.diagnostics(diagnosticsOn)
        if (diagnosticsOn) diagnosticRows = diagnostics()
    }
    property var diagnosticRows: []
    // Frames counted while the diagnostics show them; in bench mode always (main.cpp).
    Binding {
        target: page.app.frameCounter
        property: "active"
        value: true
        when: page.diagnosticsOn && !!page.app.frameCounter
    }
    // ---- About -> Open-source software: the notices and licence texts, built into the app
    // (resources, tools/make-notices.py), so they are there offline on every device (NFR-MNT-006). ----
    readonly property var licenceDocs: [
        { "title": "Notices", "file": "THIRD-PARTY-NOTICES.txt" },
        { "title": "MPL 2", "file": "MPL-2.0.txt" },
        { "title": "LGPL 3", "file": "LGPL-3.0-only.txt" },
        { "title": "GPL 3", "file": "GPL-3.0-only.txt" },
        { "title": "BSD 2-Clause", "file": "BSD-2-Clause.txt" },
        { "title": "MIT", "file": "MIT.txt" }
    ]
    property string licenceOpen: ""
    property string licenceText: ""
    // Show a text, or hide it when it is the one showing.
    function openLicence(file) {
        if (licenceOpen === file) { licenceOpen = ""; licenceText = ""; return }
        licenceText = core.licenceText(file)
        licenceOpen = file
    }
    property bool copied: false
    Timer {
        running: page.diagnosticsOn
        interval: 1000
        repeat: true
        onTriggered: page.diagnosticRows = page.diagnostics()
    }
    function megabytes(mb) {
        return mb === undefined || mb === null ? "" : mb >= 1024 ? (mb / 1024).toFixed(1) + " GB" : Math.round(mb) + " MB"
    }
    function duration(s) {
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60)
        return h > 0 ? h + " h " + m + " min" : m > 0 ? m + " min " + (s % 60) + " s" : s + " s"
    }
    // [label, value] rows; a value not known (yet) leaves its row out.
    function diagnostics() {
        const a = app, b = app.buildInfo || {}, sys = core.system || {}, c = core.charts || {}
        const rows = []
        const add = (label, value) => { if (value !== undefined && value !== null && value !== "") rows.push([label, String(value)]) }
        add("Version", (b.version || "?") + " (" + (b.commit || "?") + (b.commitDate ? ", " + b.commitDate : "") + ")")
        add("Device", sys.device)
        add("System", sys.os || b.os)
        add("Qt", b.qt ? b.qt + ", " + b.platform : "")
        add("Graphics", a.gpu)
        add("Screen", a.width + " × " + a.height + ", scale " + Screen.devicePixelRatio)
        if (sys.cpus !== undefined) {
            add("CPU", "this app " + Math.round(sys.cpu_app ?? 0) + " %, whole device " + Math.round(sys.cpu_all ?? 0)
                + " % (" + sys.cpus + " cores)")
            add("Temperature", sys.temperature_c !== undefined && sys.temperature_c !== null
                ? Math.round(sys.temperature_c) + " °C" : "Not available")
            add("Power", sys.throttled)
            add("Memory", "this app " + megabytes(sys.memory_app_mb) + ", device " + megabytes(sys.memory_used_mb)
                + " of " + megabytes(sys.memory_total_mb) + " in use")
            add("Free space", megabytes(sys.disk_free_mb))
            add("Running for", duration(sys.running_s))
        } else {
            add("CPU", "Measuring…")
        }
        if (a.frameCounter && !isNaN(a.frameCounter.fps)) add("Frame rate", a.frameCounter.fps.toFixed(1) + " a second")
        // The chart shown last (the Chart page's, or a dashboard's chart tile): since the chart
        // became a component these are its, not the window's. Calling the window's
        // threw, and the rows and the Copy and Save buttons went with it.
        const ch = a.shownChart
        if (ch) {
            const v = ch.mapViewNow()
            add("Map", "zoom " + a.zoomShown(v.zoom) + "; "
                + (ch.courseUp ? "course up" : "north up") + ", turned " + Math.round(ch.mapBearing) + "°; "
                + (ch.following ? "following the boat" : "not following"))
        }
        add("Charts", (c.chartset || "none") + (a.chartset && a.chartset.format !== undefined ? ", format " + a.chartset.format : "")
            + (sys.chart_format !== undefined ? " (this app makes " + sys.chart_format + ")" : "")
            + "; " + (c.installed_count || 0) + " charts, " + megabytes((c.installed_size || 0) / 1048576))
        add("Tide data", sys.tide_data ? "NOAA, downloaded " + sys.tide_data : "")
        add("Position", core.hasPosition ? "from " + (core.positionSource || "?") + (core.positionStale ? ", stale" : "") : "none")
        add("Connections", (core.connections || []).map(x => x.label + ": " + x.status
            + (x.status === "receiving" ? " " + Math.round(x.rate) + "/s" : "")).join("; ") || "none")
        add("Settings file", b.settingsFile)
        add("Charts folder", b.chartsFolder)
        add("Data folder", b.dataFolder)
        return rows
    }
    // The rows as text, and the settings as the core reports them, to paste into a
    // public issue: no folders (they name the computer's user), no position, no Wi-Fi names,
    // hosts or tokens.
    readonly property var privateRows: ["Settings file", "Charts folder", "Data folder"]
    function report() {
        return "OpenWater Chartplotter diagnostics\n"
            + diagnostics().filter(r => !privateRows.includes(r[0])).map(r => r[0] + ": " + r[1]).join("\n")
            + "\nSettings: " + core.settingsReport() + "\n"
    }

    // ---- Wi-Fi (FR-UI-011): the core looks for networks only while this page is open ----
    readonly property bool wifiOn: visible && section === "wifi"
    onWifiOnChanged: {
        core.wifiWatch(wifiOn)
        if (!wifiOn) { openSsid = ""; joinSsid = "" }
    }
    onHasWifiChanged: if (!hasWifi && section === "wifi") section = "connections"
    // The network whose row shows Join and Forget, and the one being given a password.
    property string openSsid: ""
    property string joinSsid: ""
    // What a network's row says under its name.
    function wifiNote(n) {
        const w = core.wifi || {}
        if (w.joining === n.ssid) return "Joining…"
        if (n.in_use) return "Connected"
        if (!n.supported) return n.security.indexOf("802.1X") >= 0
            ? "Needs a user name as well: not supported yet" : "Uses old, unsafe security (WEP): can't be joined"
        if (n.saved) return "Saved"
        return n.secure ? "" : "Open network, no password"
    }
    function chooseNetwork(n) {
        if (!n.supported || (core.wifi || {}).joining) return
        if (n.in_use || n.saved) { openSsid = openSsid === n.ssid ? "" : n.ssid; return }
        openSsid = ""
        if (!n.secure) core.wifiConnect(n.ssid, "")
        else joinSsid = n.ssid
    }

    // ---- Connections (ADR-0008): an entry of the list and its status ----
    // The running (or waiting) connection with this id, if any.
    function statusOf(id) {
        const cs = core.connections || []
        if (id !== "usb_gps") return cs.find(c => c.id === id)
        // The USB place: devices without a card of their own ("usb_gps/COM4": the list was
        // full, or a second one just like another), shown together on its one card.
        const usb = cs.filter(c => c.id.startsWith("usb_gps/")).sort((a, b) => a.address < b.address ? -1 : 1)
        if (usb.length <= 1) return usb[0]
        const order = ["receiving", "silent", "connecting", "retrying", "waiting"]
        return {
            "id": id, "kind": usb[0].kind,
            "label": usb.map(c => c.label).join(" and "),
            "status": order.find(s => usb.some(c => c.status === s)) || usb[0].status,
            "signal": (usb.find(c => !!c.signal) || {}).signal || null,
            "devices": usb
        }
    }
    // gpsd only while it's running, and a USB device only while it's plugged in, each a card of
    // its own; the USB place's card only while no device has one.
    function entryShown(e) {
        if (e.type === "gpsd" || e.type === "usb_device") return !!e.present || !!statusOf(e.id)
        if (e.type === "usb_gps")
            return !!statusOf(e.id) || !(core.connectionList || []).some(
                d => d.type === "usb_device" && (!!d.present || !!statusOf(d.id)))
        return true
    }
    function entryTitle(e, st) {
        return (e.type === "usb_gps" || e.type === "usb_device") && st ? st.label
             : e.type === "usb_device" && e.name ? e.name : e.label
    }
    // ["position", "depth", "AIS"] → "position, depth and AIS".
    function listWords(items) {
        if (!items || items.length === 0) return ""
        if (items.length === 1) return items[0]
        return items.slice(0, -1).join(", ") + " and " + items[items.length - 1]
    }
    // What's happening, in plain words: when receiving, what it's sending.
    function statusWords(c) {
        // A Signal K server sends updates (a bundle of values each), not NMEA sentences.
        // NMEA 2000 counts the gateway's lines, each a message on the boat's network.
        const unit = c.kind === "signalk" ? [" update a second", " updates a second"]
                   : c.nmea2000 ? [" message a second", " messages a second"]
                   : [" sentence a second", " sentences a second"]
        // Fewer than one a second (AIS with few ships about): no count, rather than "0 a second".
        if (c.status === "receiving")
            return "Receiving " + (c.data && c.data.length ? listWords(c.data) : "data")
                   + (Math.round(c.rate) >= 1 ? ", " + Math.round(c.rate) + (Math.round(c.rate) === 1 ? unit[0] : unit[1]) : "")
                   + (c.bad_sentences ? " (" + c.bad_sentences + " damaged)" : "")
        if (c.status === "silent") return "Connected, but no data"
        // The core's plain words, e.g. "Nothing is answering at ...", or why it waits.
        if (c.status === "retrying") return (c.last_error || "Can't connect.") + " Trying again…"
        if (c.status === "waiting") return c.last_error || "Waiting to connect to your boat network"
        // A Signal K server said no; the card has Ask again.
        if (c.status === "refused") return c.last_error || "The Signal K server said no."
        // Its certificate changed; the card has Trust it.
        if (c.status === "cert_changed") return c.last_error || "The Signal K server doesn't match the one first connected to."
        return "Connecting…"
    }
    function entryNote(e, st) {
        // The title is the protocol ("NMEA 0183 gateway") unless the user named it ("Mast
        // mux"); then the protocol goes here instead.
        const named = !!(e.name && e.name.trim())
        // What it sends, as it turned out (an NMEA 0183 gateway sending NMEA 2000 says so).
        const protocol = st && st.nmea2000 || e.type.startsWith("nmea2000") ? "NMEA 2000" : "NMEA 0183"
        const where = e.type.endsWith("_tcp") ? (named ? protocol + " from " : "From ") + e.host + ", port " + e.port
                    : e.type === "signalk" ? (named ? "Signal K at " : "") + e.host + ", port " + e.port
                        + (st && st.encrypted ? ", encrypted" : "")
                    // Whom it last heard, as the others say where they connect.
                    : e.type.endsWith("_udp") ? (named ? protocol + " broadcast" : "Broadcast")
                        + (st && st.address ? " from " + st.address.replace(/^udp from /, "") : " to everyone")
                        + ", port " + e.port
                    : st && st.address ? st.address : ""
        // gpsd has it: its data comes through gpsd's card (FR-GPS-008).
        if (e.used_by_gpsd) return "Read through gpsd"
        if (!e.on) return (where ? where + " · " : "") + "Off"
        if (!st) return e.type === "usb_gps" ? "Not plugged in" : "Starting…"
        // Several USB devices: a line each, its port and what it's doing.
        if (st.devices) return st.devices.map(c => c.address + " · " + statusWords(c)).join("\n")
        return (where ? where + " · " : "") + statusWords(st)
    }
    function defs(prefix, advanced) {
        // "alarms.on" is the Android app's (whether it keeps running off screen for alarms); the
        // alarms' own settings are on their cards (Alarms, below).
        return prefix ? core.settingsSchema.filter(d => d.key.startsWith(prefix) && d.key !== "alarms.on"
                                                        && !alarmCardKeys.includes(d.key) && !!d.advanced === advanced
                                                        && d.key !== "display.dark_mode"
                                                        && (d.key !== "display.keep_screen_on" || Qt.platform.os === "windows")) : []
    }
    // On Settings, Alarms' cards: Dangers ahead moved there from Boat.
    readonly property var alarmCardKeys: ["boat.look_ahead", "boat.look_ahead_minutes", "boat.look_ahead_width",
        "alarms.ships", "alarms.ships_distance", "alarms.ships_minutes", "alarms.beacons"]
    function schemaDef(key) { return core.settingsSchema.find(d => d.key === key) }
    function settingValue(key) {
        const d = schemaDef(key)
        return core.settings[key] ?? (d ? d.default : 0)
    }
    // A number setting as shown: "0.5 nm", "12 min", "Not set".
    function numberText(def, value) {
        const zero = (words[def.key] || {}).zero || ""
        return value === 0 && zero ? zero : app.settingText(def.key, def.unit, value)
    }
    function valueText(key) {
        const d = schemaDef(key)
        return d ? numberText(d, settingValue(key)) : ""
    }
    // Adjust (Alarms): the keys being changed, and their values until Save. Cancel, a tap outside
    // or leaving drops them, as every typed edit does.
    property var adjusting: []
    property string adjustTitle: ""
    property var draft: ({})
    function startAdjust(title, keys) {
        const d = {}
        for (const k of keys) d[k] = settingValue(k)
        draft = d
        adjustTitle = title
        adjusting = keys
    }
    function stepDraft(key, direction) {
        const d = Object.assign({}, draft)
        d[key] = app.stepValue(schemaDef(key), d[key], direction)
        draft = d
    }
    function saveAdjust() {
        for (const k of adjusting)
            if (draft[k] !== settingValue(k)) core.setSetting(k, draft[k])
        adjusting = []
    }
    onVisibleChanged: if (!visible) adjusting = []
    property bool showAdvanced: false
    // Charts isn't a page of settings: it opens the chart manager, where everything about
    // charts is, with no in-between page of two buttons.
    onSectionChanged: {
        showAdvanced = false
        adjusting = []
        if (section === "charts") {
            section = "boat"
            openCharts()
        }
    }

    // ---- The section list, on the left ----
    Rectangle {
        id: sectionList
        anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
        width: Math.min(220, page.width * 0.3)
        color: Theme.c("#e9edf0")

        Column {
            anchors { left: parent.left; right: parent.right; top: parent.top; topMargin: 12 }
            Text {
                leftPadding: 16
                bottomPadding: 8
                text: "Settings"
                font.pixelSize: 22
                font.bold: true
                color: Theme.c("#1b1f24")
            }
            Repeater {
                model: page.sections
                Rectangle {
                    required property var modelData
                    width: sectionList.width
                    height: 56
                    color: page.section === modelData.id ? Theme.c("#ffffff") : "transparent"
                    Text {
                        anchors { left: parent.left; leftMargin: 16; verticalCenter: parent.verticalCenter }
                        text: parent.modelData.title
                        font.pixelSize: 17
                        font.bold: page.section === parent.modelData.id
                        color: Theme.c("#1b1f24")
                    }
                    TapHandler { onTapped: page.section = parent.modelData.id }
                }
            }
        }
    }

    // Scroll so `item` shows, once the keyboard (if any) has come up and the page has shrunk.
    property Item revealing: null
    function reveal(item) { revealing = item; revealTimer.restart() }
    Timer {
        id: revealTimer
        interval: 120
        onTriggered: {
            const item = page.revealing
            if (!item) return
            const top = item.mapToItem(content, 0, 0).y + content.y
            const bottom = top + item.height + 24
            if (bottom > settingsFlick.contentY + settingsFlick.height)
                settingsFlick.contentY = Math.min(bottom - settingsFlick.height, settingsFlick.contentHeight - settingsFlick.height)
            else if (top - 24 < settingsFlick.contentY)
                settingsFlick.contentY = Math.max(0, top - 24)
        }
    }

    // ---- The section's settings ----
    Flickable {
        id: settingsFlick
        anchors { left: sectionList.right; right: parent.right; top: parent.top; bottom: parent.bottom }
        contentHeight: content.implicitHeight + 32
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        Column {
            id: content
            x: 24
            y: 16
            width: parent.width - 48
            spacing: 14

            Text {
                text: page.current.title
                font.pixelSize: 22
                font.bold: true
                color: Theme.c("#1b1f24")
            }

            // ---- Connections (ADR-0008): the boat network, looking for boat data, and the list
            // of connections in the order they're used ----
            Column {
                id: connPage
                visible: page.section === "connections"
                width: parent.width
                spacing: 12
                readonly property var net: page.core.network || {}
                // The Wi-Fi this plotter is on now ("" when on none, or not known yet).
                readonly property string here: net.wifi && net.wifi.length > 0 ? net.wifi[0] : ""
                // Off the boat network, the page is read-only: one button to
                // make this network the boat's, and the list dimmed. On it (or on a cable, or no
                // network), everything opens up.
                readonly property bool unlocked: net.trusted === true
                // Which entry is open for changes, and whether the add or find panel is.
                property string openId: ""
                property bool adding: false
                property bool finding: false
                onVisibleChanged: if (!visible) { openId = ""; adding = false; finding = false }
                onUnlockedChanged: if (!unlocked) { openId = ""; adding = false; finding = false }

                // The boat network (FR-DAT-013): network connections open only on it.
                Rectangle {
                    visible: connPage.here !== ""
                    width: parent.width
                    height: wifiCard.implicitHeight + 24
                    radius: 10
                    color: connPage.unlocked ? Theme.c("#ffffff") : Theme.c("#fff6dd")
                    border.color: connPage.unlocked ? Theme.c("#22000000") : Theme.c("#e0a100")
                    Column {
                        id: wifiCard
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
                        spacing: 8
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 16
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: connPage.unlocked ? "On your boat network, “" + connPage.here + "”"
                                : connPage.net.boat_wifi ? "“" + connPage.here + "” isn't your boat network"
                                : "No boat network yet"
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            text: connPage.unlocked
                                  ? "Boat data is accepted from your designated boat Wi-Fi connection only."
                                  : (connPage.net.boat_wifi ? "Your boat network is “" + connPage.net.boat_wifi + "”. " : "")
                                    + "Connections can only be set up and used on your boat network, so other networks, like a marina's, can't send this plotter data."
                        }
                        TextButton {
                            visible: !connPage.unlocked
                            text: "Make “" + connPage.here + "” my boat network"
                            onClicked: page.core.boatWifiTrust()
                        }
                        Text {
                            visible: connPage.net.trusted === true
                            text: "Wrong network?"
                            font.pixelSize: 14
                            color: Theme.keep("#ea580c")
                            TapHandler { onTapped: forgetDialog.visible = true }
                        }
                    }
                }

                // Charts and weather on a connection with a data limit (FR-ACQ-006, as on
                // Android): a phone's hotspot, or one Windows is told is metered. Off,
                // they wait for another connection, or ask first. Boat data isn't a download.
                Rectangle {
                    width: parent.width
                    height: meteredCard.implicitHeight + 24
                    radius: 10
                    color: Theme.c("#ffffff")
                    Column {
                        id: meteredCard
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
                        spacing: 4
                        Item {
                            width: parent.width
                            height: Math.max(meteredTitle.implicitHeight, meteredSwitch.height)
                            Text {
                                id: meteredTitle
                                anchors { left: parent.left; right: meteredSwitch.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
                                wrapMode: Text.WordWrap
                                text: "Limited connections for charts and weather"
                                font.pixelSize: 16
                                font.bold: true
                                color: Theme.c("#1b1f24")
                            }
                            Switch {
                                id: meteredSwitch
                                accessibleName: "Limited connections for charts and weather"
                                anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                                on: page.core.settings["downloads.metered"] === true
                                onToggled: page.core.setSetting("downloads.metered", !on)
                            }
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            text: "A phone's hotspot, or a connection set as metered. When off, they wait for another connection, or ask first. Never used for boat data."
                                  + (connPage.net.metered ? " This computer is on one now." : "")
                        }
                    }
                }

                // Find connections (ADR-0008 §3): looks for 15 seconds while
                // its panel is open (Look again for more), and stops when it closes, however it
                // closes. The button is the user's action Windows' "allow this app?" follows.
                onFindingChanged: finding ? page.core.connectionsFind() : page.core.connectionsFindStop()
                readonly property var find: page.core.finding || {}
                readonly property var found: find.found || []
                // A broadcast connection there already, and whom it last heard ("" if nobody):
                // it hears everything broadcast on its port, so another isn't offered; its
                // sender's address goes in the address box instead.
                readonly property var broadcastEntry: (page.core.connectionList || []).find(e => e.type.endsWith("_udp")) || null
                readonly property string broadcastFrom: {
                    if (!broadcastEntry) return ""
                    const st = (page.core.connections || []).find(c => c.id === broadcastEntry.id)
                    return st && st.address ? st.address.replace(/^udp from /, "") : ""
                }

                Text {
                    topPadding: 8
                    text: "Your connections"
                    font.pixelSize: 18
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 13
                    color: Theme.c("#5b6670")
                    text: connPage.unlocked
                          ? "Used from the top: when two send the same kind of data, such as the position, the higher one is used. Drag one by the dots on its left to change the order."
                          : "Network connections and the order can be changed on your boat network. A USB GPS or AIS receiver works anywhere."
                }

                // ---- Dragging a card by its grip: it follows the finger at
                // once (no long press), the others slide aside to show where it will go, and
                // the list changes when it's let go. ----
                property int dragFrom: -1       // the list index being dragged
                property int dragTo: -1         // where it would go if let go now
                property real dragDy: 0         // how far it has been moved
                property real dragStep: 0       // its height and the gap: how far others slide
                // The list index the dragged card's middle is over, among the cards shown.
                function dropTarget() {
                    const card = cards.itemAt(dragFrom)
                    if (!card) return dragFrom
                    const middle = card.y + card.height / 2 + dragDy
                    let to = dragFrom
                    for (let j = 0; j < cards.count; j++) {
                        const c = cards.itemAt(j)
                        if (!c || !c.visible || j === dragFrom) continue
                        const mid = c.y + c.height / 2
                        if (j > dragFrom && middle > mid) to = j
                        if (j < dragFrom && middle < mid && to === dragFrom) to = j
                    }
                    return to
                }
                // How far card `j` slides to make room.
                function shiftOf(j) {
                    if (dragFrom < 0 || j === dragFrom) return 0
                    if (dragFrom < dragTo && j > dragFrom && j <= dragTo) return -dragStep
                    if (dragTo < dragFrom && j >= dragTo && j < dragFrom) return dragStep
                    return 0
                }
                // Let go: move it in the core (past hidden entries too). The card stays where it
                // was dropped until the new list arrives, so it doesn't jump back for a moment.
                function drop() {
                    if (dragTo >= 0 && dragTo !== dragFrom) {
                        page.core.connectionMove(page.core.connectionList[dragFrom].id, dragTo - dragFrom)
                        dropTimer.restart()
                    } else {
                        endDrag()
                    }
                }
                function endDrag() { dragFrom = -1; dragTo = -1; dragDy = 0 }
                Connections {
                    target: page.core
                    function onConnectionListChanged() { connPage.endDrag() }
                }
                Timer { id: dropTimer; interval: 1500; onTriggered: connPage.endDrag() }

                // One card per entry. gpsd shows only while it's running: it's rare, and a row
                // saying "not running" means nothing to most sailors.
                Repeater {
                    id: cards
                    model: page.core.connectionList
                    Rectangle {
                        id: entryCard
                        required property var modelData
                        required property int index
                        readonly property var e: modelData
                        readonly property var st: page.statusOf(e.id)
                        readonly property bool network: e.type.endsWith("_tcp") || e.type.endsWith("_udp") || e.type === "signalk"
                        // Connections to a device at an address (not a broadcast).
                        readonly property bool hasHost: e.type.endsWith("_tcp") || e.type === "signalk"
                        readonly property bool open: connPage.openId === e.id
                        readonly property bool dragged: connPage.dragFrom === index
                        visible: page.entryShown(e)
                        width: connPage.width
                        height: visible ? entryCol.implicitHeight + 20 : 0
                        radius: 10
                        color: Theme.c("#ffffff")
                        border.color: dragged ? Theme.keep("#ea580c") : Theme.c("#22000000")
                        border.width: dragged ? 2 : 1
                        // Off the boat network, network connections are read-only; this device's
                        // own GPS (USB, gpsd) works anywhere, so it can still be turned on or off.
                        readonly property bool locked: !connPage.unlocked && network
                        enabled: !locked
                        opacity: (e.on ? 1 : 0.7) * (locked ? 0.55 : 1)
                        z: dragged ? 2 : 0
                        // A Translate moves what's drawn without moving the card in the Column: the layout stays
                        // put.
                        transform: Translate {
                            y: entryCard.dragged ? connPage.dragDy : connPage.shiftOf(entryCard.index)
                            Behavior on y {
                                enabled: !entryCard.dragged
                                NumberAnimation { duration: 120; easing.type: Easing.OutQuad }
                            }
                        }
                        // A network connection opens for changes with a tap on its name or
                        // words (not the whole card: its buttons would open it too).
                        function toggleOpen() { if (network) connPage.openId = open ? "" : e.id }
                        // Changes are kept only with Save (or Enter), as elsewhere in the app;
                        // closing it otherwise, or Cancel, puts back what's saved.
                        onOpenChanged: reset()
                        Component.onCompleted: reset()
                        function reset() {
                            hostInput.text = e.host || ""
                            portInput.text = String(e.port || "")
                            nameInput.text = e.name || ""
                        }
                        readonly property bool changed: (hasHost && hostInput.text.trim() !== (e.host || ""))
                            || Number(portInput.text) !== e.port || nameInput.text.trim() !== (e.name || "")
                        readonly property bool valid: Number(portInput.text) > 0 && (!hasHost || hostInput.text.trim() !== "")
                        function save() {
                            if (!changed || !valid) return
                            const fields = { "port": Number(portInput.text), "name": nameInput.text.trim() }
                            if (hasHost) fields.host = hostInput.text.trim()
                            page.core.connectionSet(e.id, fields)
                            connPage.openId = ""
                        }

                        // The grip: two columns of dots, the usual sign of "drag me".
                        Grid {
                            anchors { left: parent.left; leftMargin: 14; verticalCenter: parent.verticalCenter }
                            columns: 2
                            spacing: 4
                            Repeater {
                                model: 6
                                Rectangle { width: 5; height: 5; radius: 2.5; color: connPage.unlocked ? Theme.c("#9aa5ae") : Theme.c("#d5dbe0") }
                            }
                        }
                        // The grip's area, the card's full height. A MouseArea (it gets touches
                        // too) that keeps the drag from the page's scrolling (preventStealing).
                        MouseArea {
                            anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                            width: 44
                            // The order is changed only on the boat network, like the rest.
                            enabled: connPage.unlocked
                            preventStealing: true
                            cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                            property real startY: 0
                            // In the page's coordinates, which don't move with the card.
                            function pageY(m) { return mapToItem(connPage, 0, m.y).y }
                            onPressed: (m) => {
                                dropTimer.stop()
                                startY = pageY(m)
                                connPage.dragStep = entryCard.height + connPage.spacing
                                connPage.dragDy = 0
                                connPage.dragTo = entryCard.index
                                connPage.dragFrom = entryCard.index
                            }
                            onPositionChanged: (m) => {
                                if (!pressed || connPage.dragFrom !== entryCard.index) return
                                connPage.dragDy = pageY(m) - startY
                                connPage.dragTo = connPage.dropTarget()
                            }
                            onReleased: connPage.drop()
                            onCanceled: connPage.endDrag()
                        }
                        Column {
                            id: entryCol
                            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14; leftMargin: 44 }
                            spacing: 10
                            Row {
                                width: parent.width
                                spacing: 12
                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: 14; height: 14; radius: 7
                                    readonly property string s: entryCard.st ? entryCard.st.status : ""
                                    // Gray: off, not there, or waiting for the boat network (nothing wrong).
                                    color: s === "receiving" ? Theme.keep("#2f9e44") : s === "retrying" ? Theme.keep("#d92d20")
                                         : s === "" || s === "waiting" ? Theme.keep("#c3cbd2") : Theme.keep("#e0a100")
                                }
                                Column {
                                    width: parent.width - 14 - 24 - onOff.width
                                    anchors.verticalCenter: parent.verticalCenter
                                    Text {
                                        width: parent.width
                                        elide: Text.ElideRight
                                        text: page.entryTitle(entryCard.e, entryCard.st) + (entryCard.network ? (entryCard.open ? "  ▾" : "  ▸") : "")
                                        font.pixelSize: 16
                                        font.bold: true
                                        color: Theme.c("#1b1f24")
                                        TapHandler { onTapped: entryCard.toggleOpen() }
                                    }
                                    Text {
                                        width: parent.width
                                        wrapMode: Text.WordWrap
                                        font.pixelSize: 14
                                        color: Theme.c("#5b6670")
                                        text: page.entryNote(entryCard.e, entryCard.st)
                                        TapHandler { onTapped: entryCard.toggleOpen() }
                                    }
                                    // The system's own message, for troubleshooting: behind a
                                    // tap, off the default path (NFR-USE-005).
                                    Text {
                                        id: detailsLink
                                        property bool shown: false
                                        visible: !!entryCard.st && !!entryCard.st.detail && (entryCard.st.status === "retrying" || entryCard.st.status === "cert_changed")
                                        textFormat: Text.PlainText
                                        text: shown ? "Details: " + entryCard.st.detail : "Details"
                                        width: parent.width
                                        wrapMode: Text.WordWrap
                                        font.pixelSize: 13
                                        color: Theme.keep("#ea580c")
                                        TapHandler { onTapped: detailsLink.shown = !detailsLink.shown }
                                    }
                                    // A Signal K server said no: asked again only when the user says
                                    // so (the Signal K spec), then approved on the server's page.
                                    TextButton {
                                        visible: !!entryCard.st && entryCard.st.status === "refused"
                                        text: "Ask again"
                                        onClicked: page.core.connectionAskAgain(entryCard.e.id)
                                    }
                                    // Its certificate changed: read again only if the user
                                    // says it's still their server (signalk_net.rs).
                                    TextButton {
                                        visible: !!entryCard.st && entryCard.st.status === "cert_changed"
                                        text: "Trust it"
                                        onClicked: page.core.connectionTrustServer(entryCard.e.id)
                                    }
                                    // This connection's own GPS signal, if it sends one.
                                    SignalBars {
                                        visible: !!entryCard.st && !!entryCard.st.signal
                                        level: entryCard.st && entryCard.st.signal ? entryCard.st.signal.level : "none"
                                        satellites: entryCard.st && entryCard.st.signal ? entryCard.st.signal.satellites : undefined
                                        textSize: 14
                                        textColour: Theme.c("#5b6670")
                                    }
                                }
                                Switch {
                                    id: onOff
                                    accessibleName: page.entryTitle(entryCard.e, entryCard.st)
                                    anchors.verticalCenter: parent.verticalCenter
                                    on: entryCard.e.on === true
                                    onToggled: page.core.connectionSet(entryCard.e.id, { "on": !entryCard.e.on })
                                }
                            }
                            // Open: its address, port and name, and Remove.
                            Column {
                                visible: entryCard.open
                                width: parent.width
                                spacing: 10
                                Row {
                                    spacing: 12
                                    LabelledInput {
                                        id: hostInput
                                        visible: entryCard.hasHost
                                        label: "Address"
                                        width: 260
                                        onDone: entryCard.save()
                                    }
                                    LabelledInput {
                                        id: portInput
                                        label: "Port"
                                        width: 110
                                        number: true
                                        onDone: entryCard.save()
                                    }
                                }
                                LabelledInput {
                                    id: nameInput
                                    label: "Name (optional)"
                                    width: Math.min(382, parent.width)
                                    onDone: entryCard.save()
                                }
                                // Which device it is on the Signal K server's page (its
                                // Identifier, or Client ID), when several look alike there.
                                Text {
                                    visible: !!entryCard.e.device_code
                                    width: parent.width
                                    wrapMode: Text.WordWrap
                                    font.pixelSize: 13
                                    color: Theme.c("#5b6670")
                                    text: "On the Signal K server's page, this connection's Identifier starts " + entryCard.e.device_code + "."
                                }
                                // Save and Cancel as in the add form; Remove apart, on the right,
                                // so it isn't pressed for Cancel.
                                Item {
                                    width: parent.width
                                    height: saveRow.height
                                    Row {
                                        id: saveRow
                                        spacing: 12
                                        TextButton {
                                            text: "Save"
                                            enabled: entryCard.changed && entryCard.valid
                                            onClicked: entryCard.save()
                                        }
                                        TextButton { text: "Cancel"; light: true; onClicked: connPage.openId = "" }
                                    }
                                    TextButton {
                                        anchors.right: parent.right
                                        text: "Remove"
                                        light: true
                                        onClicked: { connPage.openId = ""; page.core.connectionRemove(entryCard.e.id) }
                                    }
                                }
                            }
                        }
                    }
                }

                // Two ways to add one: find what's on the network, or type an address.
                Row {
                    visible: connPage.unlocked && !connPage.adding && !connPage.finding
                    spacing: 12
                    TextButton { text: "Find connections"; onClicked: connPage.finding = true }
                    TextButton {
                        text: "Add by address"
                        light: true
                        onClicked: { connPage.adding = true; addHost.text = connPage.broadcastFrom; addName.text = ""; addPort.text = "10110"; addKind.kind = "nmea0183" }
                    }
                }

                // ---- Find connections: what answered, each with its own Add, next to its words
                // (a wide screen put a right-hand button out of sight) ----
                Rectangle {
                    visible: connPage.unlocked && connPage.finding
                    width: parent.width
                    height: findCol.implicitHeight + 28
                    radius: 10
                    color: Theme.c("#e9edf0")
                    Column {
                        id: findCol
                        x: 14; y: 14
                        width: parent.width - 28
                        spacing: 12
                        Text {
                            text: "Find connections"
                            font.pixelSize: 17
                            font.bold: true
                            color: Theme.c("#1b1f24")
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                            visible: text !== ""
                            text: connPage.find.active === true
                                  ? "Looking for boat data on this network…"
                                  : connPage.found.length === 0
                                  ? "Nothing found. Check that the device is on and on this network, then look again, or add it by its address."
                                  : ""
                        }
                        Repeater {
                            model: connPage.found
                            Rectangle {
                                id: foundCard
                                required property var modelData
                                readonly property var f: modelData
                                readonly property bool here: f.host === "localhost"
                                // Narrow, so Add stays next to what it adds.
                                width: Math.min(parent.width, 560)
                                height: foundRow.implicitHeight + 20
                                radius: 8
                                color: Theme.c("#ffffff")
                                border.color: Theme.c("#22000000")
                                Row {
                                    id: foundRow
                                    x: 12
                                    anchors.verticalCenter: parent.verticalCenter
                                    spacing: 12
                                    Column {
                                        width: foundCard.width - 36 - foundAdd.width
                                        anchors.verticalCenter: parent.verticalCenter
                                        Text {
                                            width: parent.width
                                            elide: Text.ElideRight
                                            font.pixelSize: 16
                                            font.bold: true
                                            color: Theme.c("#1b1f24")
                                            // What it is, as on the gear and the connection cards;
                                            // where it is, below.
                                            // A broadcast is a gateway too: added by its address, and
                                            // the app works out how it sends.
                                            text: foundCard.f.kind === "signalk" ? "Signal K server"
                                                : foundCard.f.kind === "nmea2000" || foundCard.f.nmea2000 ? "NMEA 2000 gateway"
                                                : "NMEA 0183 gateway"
                                        }
                                        Text {
                                            width: parent.width
                                            wrapMode: Text.WordWrap
                                            font.pixelSize: 14
                                            color: Theme.c("#5b6670")
                                            readonly property string sends: foundCard.f.data && foundCard.f.data.length ? ": " + page.listWords(foundCard.f.data) : ""
                                            // "this computer (NAV-LAPTOP)"; a server elsewhere by its
                                            // computer's name and address, a gateway by its address.
                                            readonly property string thisComputer: "this computer" + (connPage.find.computer ? " (" + connPage.find.computer + ")" : "")
                                            readonly property string where: foundCard.here ? thisComputer
                                                : foundCard.f.name ? foundCard.f.name + " (" + foundCard.f.host + ")" : foundCard.f.host
                                            textFormat: Text.PlainText
                                            text: (foundCard.here ? "On " : foundCard.f.name ? "On " : "At ") + where + ", port " + foundCard.f.port + sends
                                        }
                                    }
                                    TextButton {
                                        id: foundAdd
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: "Add"
                                        // The panel stays open: there may be more to add.
                                        onClicked: {
                                            const f = foundCard.f
                                            if (f.kind === "signalk") page.core.connectionAdd(f.host, f.port, f.name, "signalk")
                                            else page.core.connectionAdd(f.host, f.port, "", f.kind === "nmea2000" || f.nmea2000 ? "nmea2000" : "")
                                        }
                                    }
                                }
                            }
                        }
                        Row {
                            spacing: 12
                            TextButton {
                                text: "Look again"
                                enabled: connPage.find.active !== true
                                onClicked: page.core.connectionsFind()
                            }
                            // Cancel while it's looking, Done once it has.
                            TextButton { text: connPage.find.active === true ? "Cancel" : "Done"; light: true; onClicked: connPage.finding = false }
                        }
                    }
                }

                // ---- Add by address: a device sending on an address and port (a multiplexer,
                // a gateway) or a Signal K server. A gateway that broadcasts instead of taking a
                // connection works too: the app listens for it, so there's no choice to make; the
                // user types what the gateway's settings say. ----
                Rectangle {
                    visible: connPage.unlocked && connPage.adding
                    width: parent.width
                    height: addCol.implicitHeight + 28
                    radius: 10
                    color: Theme.c("#e9edf0")
                    Column {
                        id: addCol
                        x: 14; y: 14
                        width: parent.width - 28
                        spacing: 12
                        Text {
                            text: "Add by address"
                            font.pixelSize: 17
                            font.bold: true
                            color: Theme.c("#1b1f24")
                        }
                        // The protocol first, in the names the boat's gear uses.
                        Flow {
                            id: addKind
                            property string kind: "nmea0183"
                            width: parent.width
                            spacing: 8
                            // The usual port goes with each kind, unless one was typed.
                            function choose(k) {
                                const usual = { "nmea0183": "10110", "nmea2000": "1457", "signalk": "3000" }
                                if (addPort.text === "" || addPort.text === usual[kind]) addPort.text = usual[k]
                                kind = k
                            }
                            ChoiceButton { text: "NMEA 0183 gateway"; chosen: addKind.kind === "nmea0183"; onClicked: addKind.choose("nmea0183") }
                            ChoiceButton { text: "NMEA 2000 gateway"; chosen: addKind.kind === "nmea2000"; onClicked: addKind.choose("nmea2000") }
                            ChoiceButton { text: "Signal K server"; chosen: addKind.kind === "signalk"; onClicked: addKind.choose("signalk") }
                        }
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 13
                            color: Theme.c("#5b6670")
                            text: addKind.kind === "signalk"
                                  ? "A Signal K server on the boat, often a Raspberry Pi running OpenPlotter. Its address is the Pi's, e.g. 10.10.10.1 or openplotter.local; the port is usually 3000. If the server asks, approve OpenWater on its own page, under Security, then Access Requests."
                                  : addKind.kind === "nmea2000"
                                  ? "A gateway on the boat's NMEA 2000 network, such as a Yacht Devices YDWG-02 or YDEN-02, sending over Wi-Fi or Ethernet. In the gateway's settings, set one of its servers to the RAW protocol; then type the gateway's address (e.g. 192.168.4.1) and that server's port (1457 in its manual)."
                                  : connPage.broadcastFrom !== "" && addHost.text.trim() === connPage.broadcastFrom
                                  ? "Your broadcast connection hears " + connPage.broadcastFrom + ", so its address is filled in: most gateways that broadcast also take a direct connection. The port is usually 10110; if nothing answers, check the gateway's manual."
                                  : "A multiplexer, Wi-Fi gateway or AIS transponder sending NMEA 0183 over Wi-Fi or Ethernet. Its address is in its manual or its settings page, e.g. 192.168.4.1; the port is usually 10110."
                        }
                        Row {
                            spacing: 12
                            LabelledInput { id: addHost; label: "Address"; width: 260 }
                            LabelledInput { id: addPort; label: "Port"; width: 110; number: true }
                        }
                        LabelledInput { id: addName; label: "Name (optional)"; width: Math.min(382, parent.width) }
                        Row {
                            spacing: 12
                            TextButton {
                                text: "Add"
                                enabled: addHost.text.trim() !== "" && Number(addPort.text) > 0
                                onClicked: {
                                    page.core.connectionAdd(addHost.text.trim(), Number(addPort.text), addName.text.trim(),
                                                            addKind.kind === "nmea0183" ? "" : addKind.kind)
                                    connPage.adding = false
                                }
                            }
                            TextButton { text: "Cancel"; light: true; onClicked: connPage.adding = false }
                        }
                    }
                }

                // A connection given when the app was started, for testing: first, not saved.
                Repeater {
                    model: (page.core.connections || []).filter(c => c.id === "manual")
                    Text {
                        required property var modelData
                        width: connPage.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 14
                        color: Theme.c("#5b6670")
                        text: "Also used first, until the app is closed: " + modelData.label + ". "
                              + page.statusWords(modelData)
                    }
                }
            }

            // ---- Alarms (as on Android): a card per alarm with its switch,
            // what it does, its values and Adjust, and why it can't warn now. Dangers ahead first:
            // it needs only charts, while most boats have no AIS. ----
            Column {
                id: alarmsPage
                visible: page.section === "alarms"
                width: parent.width
                spacing: 14
                readonly property string noAis: page.core.aisHeard ? ""
                    : "AIS not detected. This feature requires an AIS receiver on one of your connections."
                readonly property string noCharts: ((page.core.charts || {}).installed_count || 0) > 0 ? ""
                    : "There are no charts on this device yet, so this can't warn you."
                readonly property string aheadCharts: {
                    const detail = ((page.core.ahead || {}).charts || {}).detail
                    return detail === "less" ? "The chart where you are is less detailed than others you can download, so this may miss small dangers."
                         : detail === "none" ? "There's no chart where you are, so this can't warn you." : ""
                }
                AlarmSetting {
                    key: "boat.look_ahead"
                    note: alarmsPage.noCharts || alarmsPage.aheadCharts
                    values: page.valueText("boat.look_ahead_minutes") + " ahead, "
                            + page.valueText("boat.look_ahead_width") + " either side"
                    adjust: ["boat.look_ahead_minutes", "boat.look_ahead_width"]
                }
                AlarmSetting {
                    key: "alarms.ships"
                    note: alarmsPage.noAis
                    values: "Closer than " + page.valueText("alarms.ships_distance")
                            + ", within " + page.valueText("alarms.ships_minutes")
                    adjust: ["alarms.ships_distance", "alarms.ships_minutes"]
                }
                AlarmSetting { key: "alarms.beacons"; note: alarmsPage.noAis }
            }

            Repeater {
                model: page.defs(page.current.prefix, false)
                delegate: settingRow
            }

            // Test: the alarm in 5 s, as a real one, to check this screen's
            // speaker (on a Pi, often the HDMI screen's) and its volume.
            Rectangle {
                id: testCard
                visible: page.section === "alarms"
                readonly property var test: page.core.alarmTest || {}
                readonly property bool testing: test.left_s !== undefined
                width: parent.width
                height: testColumn.implicitHeight + 28
                radius: 10
                color: Theme.c("#ffffff")
                Column {
                    id: testColumn
                    x: 14; y: 14
                    width: parent.width - 28
                    spacing: 8
                    Text { text: "Test the alarm"; font.pixelSize: 17; font.bold: true; color: Theme.c("#1b1f24") }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        font.pixelSize: 14
                        color: Theme.c("#5b6670")
                        text: page.core.settings["alarms.sound"] === false
                              ? "Sounds an alarm in 5 seconds. Sound on this screen is off, so it only shows."
                              : "Sounds an alarm in 5 seconds, as a real one would, so you can check the speaker and volume."
                    }
                    TextButton {
                        text: testCard.testing ? "Stop the test" : "Test"
                        light: true
                        onClicked: testCard.testing ? page.core.alarmTestStop() : page.core.alarmTestStart()
                    }
                    Text {
                        visible: testCard.testing
                        text: testCard.test.sounding ? "Sounding now" : "Sounds in " + Math.ceil(testCard.test.left_s || 0) + " s"
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                }
            }

            // Dark mode (as Android): pictures of the same chart under light or
            // dark controls. Only for Day: Dusk and Night are dark already. "Same as Windows" only
            // where there's a system setting to follow; elsewhere that's Light.
            Rectangle {
                id: darkCard
                visible: page.section === "display"
                readonly property bool followsSystem: Qt.platform.os === "windows"
                readonly property string chosen: {
                    const m = page.core.settings["display.dark_mode"] ?? "system"
                    return m === "system" && !followsSystem ? "light" : m
                }
                width: parent.width
                height: darkColumn.implicitHeight + 28
                radius: 10
                color: Theme.c("#ffffff")
                Column {
                    id: darkColumn
                    x: 14; y: 14
                    width: parent.width - 28
                    spacing: 10
                    Text { text: "Dark mode"; font.pixelSize: 17; font.bold: true; color: Theme.c("#1b1f24") }
                    Text {
                        visible: Theme.chart !== "day"
                        text: "Dusk and Night are already dark."
                        font.pixelSize: 14
                        color: Theme.c("#5b6670")
                    }
                    Row {
                        visible: Theme.chart === "day"
                        spacing: 12
                        Repeater {
                            model: (darkCard.followsSystem ? [{ "id": "system", "text": "Same as Windows" }] : [])
                                   .concat([{ "id": "light", "text": "Light" }, { "id": "dark", "text": "Dark" }])
                            Column {
                                id: darkChoice
                                required property var modelData
                                readonly property bool on: darkCard.chosen === modelData.id
                                spacing: 6
                                Item {
                                    width: 150; height: 100
                                    DarkPicture {
                                        id: darkPic
                                        anchors.fill: parent
                                        mode: darkChoice.modelData.id
                                        layer.enabled: true
                                        layer.effect: MultiEffect {
                                            maskEnabled: true
                                            maskSource: darkMask
                                            maskThresholdMin: 0.5
                                            maskSpreadAtMin: 1.0
                                        }
                                    }
                                    Rectangle {
                                        id: darkMask
                                        anchors.fill: parent
                                        radius: 12
                                        visible: false
                                        layer.enabled: true
                                        color: Theme.keep("#000000")
                                    }
                                    Rectangle {
                                        anchors.fill: parent
                                        radius: 12
                                        color: "transparent"
                                        border.width: darkChoice.on ? 3 : 1
                                        border.color: darkChoice.on ? Theme.keep("#ea580c") : Theme.c("#8b96a0")
                                    }
                                    TapHandler {
                                        gesturePolicy: TapHandler.ReleaseWithinBounds
                                        onTapped: page.core.setSetting("display.dark_mode", darkChoice.modelData.id)
                                    }
                                }
                                Text {
                                    width: 150
                                    horizontalAlignment: Text.AlignHCenter
                                    text: darkChoice.modelData.text
                                    font.pixelSize: 15
                                    font.weight: darkChoice.on ? Font.Medium : Font.Normal
                                    color: Theme.c("#1b1f24")
                                }
                            }
                        }
                    }
                }
            }

            // Section-specific contents that aren't settings (yet).
            Text {
                visible: page.section === "display"
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                color: Theme.c("#5b6670")
                text: "The screen lock will be here."
            }
            Text {
                visible: page.section === "about"
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                lineHeight: 1.3
                color: Theme.c("#1b1f24")
                text: "OpenWater Chartplotter, version " + ((app.buildInfo || {}).version || "?") + ".\n\n"
                      + "Charts: NOAA Electronic Navigational Charts. World map: made with Natural Earth.\n\n"
                      + ((core.system || {}).tide_data ? "Tides: predictions from NOAA CO-OPS data, downloaded " + core.system.tide_data + ".\n\n" : "")
                      + "Test version: not for navigation."
            }
            // How to reach us. The address is written out because a boat's screen may have no
            // browser; the button is a convenience where there is one.
            Column {
                visible: page.section === "about"
                width: parent.width
                spacing: 8
                Text {
                    topPadding: 8
                    text: "Website and contact"
                    font.pixelSize: 18
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 14
                    color: Theme.c("#5b6670")
                    text: "News, help and ways to get in touch: openwaterplotter.com"
                }
                Flow {
                    width: parent.width
                    spacing: 10
                    TextButton {
                        text: "Open openwaterplotter.com"
                        onClicked: Qt.openUrlExternally("https://openwaterplotter.com")
                    }
                    // (Android's About has it too, as the Play Store asks.)
                    TextButton {
                        text: "Privacy policy"
                        onClicked: Qt.openUrlExternally("https://openwaterplotter.com/privacy/")
                    }
                }
            }
            // Qt's LGPL asks that its licence can be read from the app; the notices cover the rest.
            Column {
                visible: page.section === "about"
                width: parent.width
                spacing: 8
                Text {
                    topPadding: 8
                    text: "Open-source software"
                    font.pixelSize: 18
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 14
                    color: Theme.c("#5b6670")
                    text: "OpenWater is built on open-source software. Tap to read the notices and the licenses."
                }
                Flow {
                    width: parent.width
                    spacing: 10
                    Repeater {
                        model: page.licenceDocs
                        TextButton {
                            required property var modelData
                            text: modelData.title
                            light: page.licenceOpen !== modelData.file
                            onClicked: page.openLicence(modelData.file)
                        }
                    }
                }
                Text {
                    visible: page.licenceOpen !== ""
                    width: parent.width
                    wrapMode: Text.WordWrap
                    textFormat: Text.PlainText
                    font.pixelSize: 13
                    color: Theme.c("#1b1f24")
                    text: page.licenceText
                }
            }

            // For bug reports: which build, what device, how hard it's
            // working, where the map is and what's installed. Copy or save it to send with a
            // report. The core samples the device only while this is open (core.diagnostics).
            Column {
                visible: page.section === "about"
                width: parent.width
                spacing: 6
                Text {
                    topPadding: 8
                    text: "For bug reports"
                    font.pixelSize: 18
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Repeater {
                    model: page.diagnosticRows
                    Row {
                        required property var modelData
                        width: content.width
                        spacing: 12
                        Text {
                            width: 130
                            text: parent.modelData[0]
                            font.pixelSize: 14
                            color: Theme.c("#5b6670")
                        }
                        Text {
                            width: parent.width - 142
                            wrapMode: Text.WrapAnywhere
                            text: parent.modelData[1]
                            font.pixelSize: 14
                            color: Theme.c("#1b1f24")
                        }
                    }
                }
                Row {
                    topPadding: 8
                    spacing: 12
                    TextButton {
                        text: page.copied ? "Copied" : "Copy"
                        onClicked: {
                            page.core.copyText(page.report())
                            page.copied = true
                            copiedTimer.restart()
                        }
                    }
                    TextButton {
                        text: "Save to a file"
                        onClicked: page.core.saveReport(page.report())
                    }
                }
                Timer { id: copiedTimer; interval: 2000; onTriggered: page.copied = false }
            }

            // ---- Time zone (FR-UI-014): what it is, the usual ones in plain words, then any ----
            Column {
                id: timePage
                visible: page.section === "time"
                width: parent.width
                spacing: 10
                readonly property var tz: page.core.timeZone || {}
                // Read when the page first opens: it doesn't change.
                property var zones: ({})
                onVisibleChanged: if (visible && !zones.all) zones = page.core.timeZones()
                readonly property var all: zones.all || []
                readonly property var regions: {
                    const seen = []
                    for (const z of all) {
                        const r = z.split("/")[0]
                        if (z.includes("/") && !seen.includes(r)) seen.push(r)
                    }
                    return seen
                }
                // "": the usual ones and the regions; else the zones of that region.
                property string region: ""

                component ZoneRow: Rectangle {
                    id: zoneRow
                    property string label: ""
                    property bool inUse: false
                    signal chosen()
                    width: timePage.width
                    height: Math.max(52, zoneLabel.implicitHeight + 20)
                    radius: 10
                    color: Theme.c("#ffffff")
                    border.color: inUse ? Theme.keep("#ea580c") : Theme.c("#22000000")
                    border.width: inUse ? 2 : 1
                    Text {
                        id: zoneLabel
                        anchors { left: parent.left; right: parent.right; margins: 14; verticalCenter: parent.verticalCenter }
                        wrapMode: Text.WordWrap
                        text: zoneRow.label
                        font.pixelSize: 17
                        font.bold: zoneRow.inUse
                        color: Theme.c("#1b1f24")
                    }
                    TapHandler { onTapped: zoneRow.chosen() }
                }

                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 13
                    color: Theme.c("#5b6670")
                    text: "The times on this plotter, such as high and low tides and arrival times, are in this time zone."
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 17
                    font.bold: true
                    color: Theme.c("#1b1f24")
                    text: { void page.app.clockNow; const d = new Date(); return Qt.formatDate(d, "ddd MMM d") + ", " + page.app.clockOf(d) + "  ·  " + (timePage.tz.name || "") }
                }
                Text {
                    visible: !!timePage.tz.error
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#b42318")
                    text: timePage.tz.error || ""
                }
                Text {
                    id: timeDetails
                    property bool open: false
                    visible: !!timePage.tz.error && !!timePage.tz.detail
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 13
                    color: Theme.c("#5b6670")
                    textFormat: Text.PlainText
                    text: open ? "Details: " + timePage.tz.detail : "Details"
                    TapHandler { onTapped: timeDetails.open = !timeDetails.open }
                }
                Repeater {
                    model: timePage.region === "" ? (timePage.zones.common || []) : []
                    ZoneRow {
                        required property var modelData
                        label: modelData.name
                        inUse: modelData.zone === timePage.tz.zone
                        onChosen: page.core.timeZoneSet(modelData.zone)
                    }
                }
                Text {
                    visible: timePage.region === "" && timePage.regions.length > 0
                    topPadding: 8
                    text: "Somewhere else"
                    font.pixelSize: 17
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Repeater {
                    model: timePage.region === "" ? timePage.regions : []
                    ZoneRow {
                        required property var modelData
                        label: modelData.replace(/_/g, " ")
                        onChosen: timePage.region = modelData
                    }
                }
                // One region's zones.
                ZoneRow {
                    visible: timePage.region !== ""
                    label: "‹ Back"
                    onChosen: timePage.region = ""
                }
                Repeater {
                    model: timePage.region === "" ? [] : timePage.all.filter(z => z.startsWith(timePage.region + "/"))
                    ZoneRow {
                        required property var modelData
                        label: modelData.slice(timePage.region.length + 1).replace(/_/g, " ").replace(/\//g, ", ")
                        inUse: modelData === timePage.tz.zone
                        onChosen: page.core.timeZoneSet(modelData)
                    }
                }
            }

            // ---- Wi-Fi (FR-UI-011): on or off, what it's joined, the networks around ----
            Column {
                id: wifiPage
                visible: page.section === "wifi"
                width: parent.width
                spacing: 10
                readonly property var w: page.core.wifi || {}

                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 13
                    color: Theme.c("#5b6670")
                    text: "Connect this plotter to a Wi-Fi network: your boat's router, a marina's, or your phone's hotspot. For downloading charts and receiving boat data over the network."
                }
                Row {
                    spacing: 16
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Wi-Fi"
                        font.pixelSize: 17
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Switch {
                        anchors.verticalCenter: parent.verticalCenter
                        on: !!wifiPage.w.enabled
                        accessibleName: "Wi-Fi"
                        onToggled: page.core.wifiEnable(!wifiPage.w.enabled)
                    }
                }
                // What it's joined, or trying to; what went wrong last.
                Rectangle {
                    visible: !!wifiPage.w.enabled
                    width: parent.width
                    height: statusCol.implicitHeight + 24
                    radius: 10
                    color: wifiPage.w.error ? Theme.c("#fdecea") : Theme.c("#ffffff")
                    border.color: wifiPage.w.error ? Theme.c("#d92d20") : Theme.c("#22000000")
                    Column {
                        id: statusCol
                        anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
                        spacing: 4
                        Text {
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 16
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: wifiPage.w.joining ? "Joining " + wifiPage.w.joining + "…"
                                : wifiPage.w.connected ? "Connected to " + wifiPage.w.connected
                                : "Not connected"
                        }
                        Text {
                            visible: !!wifiPage.w.error
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 14
                            color: Theme.c("#1b1f24")
                            text: wifiPage.w.error || ""
                        }
                        Text {
                            id: wifiDetails
                            property bool open: false
                            visible: !!wifiPage.w.detail
                            width: parent.width
                            wrapMode: Text.WordWrap
                            font.pixelSize: 13
                            color: Theme.keep("#ea580c")
                            textFormat: Text.PlainText
                            text: open ? "Details: " + wifiPage.w.detail : "Details"
                            TapHandler { onTapped: wifiDetails.open = !wifiDetails.open }
                        }
                    }
                }
                Item {
                    visible: !!wifiPage.w.enabled
                    width: parent.width
                    height: 32
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Networks nearby"
                        font.pixelSize: 17
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        anchors { right: parent.right; verticalCenter: parent.verticalCenter }
                        text: wifiPage.w.scanning ? "Looking…" : "Look again"
                        font.pixelSize: 15
                        color: wifiPage.w.scanning ? Theme.c("#5b6670") : Theme.keep("#ea580c")
                        TapHandler { enabled: !wifiPage.w.scanning; onTapped: page.core.wifiScan() }
                    }
                }
                Text {
                    visible: !!wifiPage.w.enabled && (wifiPage.w.networks || []).length === 0
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                    text: "Looking for networks…"
                }
                Text {
                    visible: wifiPage.w.enabled === false
                    width: parent.width
                    wrapMode: Text.WordWrap
                    font.pixelSize: 15
                    color: Theme.c("#5b6670")
                    text: "Wi-Fi is off. Turn it on to see the networks nearby."
                }
                // The networks, kept as rows that are updated in place, so the list scrolls
                // smoothly on a slow device. The core sends a new list every few
                // seconds; a Repeater given a new list rebuilds every row, the page is short for a
                // moment and a scroll in progress jumps or stops. A ListModel's set() only changes
                // what's in a row.
                ListModel { id: networkModel }
                function syncNetworks() {
                    const list = wifiPage.w.enabled ? (wifiPage.w.networks || []) : []
                    for (let i = 0; i < list.length; i++) {
                        const n = list[i]
                        const row = { "ssid": n.ssid, "signal": n.signal, "security": n.security, "secure": n.secure,
                                      "supported": n.supported, "saved": n.saved, "in_use": n.in_use }
                        if (i < networkModel.count) networkModel.set(i, row)
                        else networkModel.append(row)
                    }
                    if (networkModel.count > list.length)
                        networkModel.remove(list.length, networkModel.count - list.length)
                }
                Connections {
                    target: page.core
                    function onWifiChanged() { wifiPage.syncNetworks() }
                }
                Component.onCompleted: syncNetworks()
                Repeater {
                    model: networkModel
                    Rectangle {
                        id: netRow
                        // A row's fields: ssid, signal, secure, supported, saved, in_use.
                        required property var model
                        readonly property bool expanded: page.openSsid === model.ssid
                        width: wifiPage.width
                        height: netCol.implicitHeight + 20
                        radius: 10
                        color: Theme.c("#ffffff")
                        border.color: model.in_use ? Theme.keep("#ea580c") : Theme.c("#22000000")
                        border.width: model.in_use ? 2 : 1
                        opacity: model.supported ? 1 : 0.55
                        TapHandler { onTapped: page.chooseNetwork(netRow.model) }
                        Column {
                            id: netCol
                            anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter; margins: 14 }
                            spacing: 10
                            Row {
                                width: parent.width
                                spacing: 14
                                WifiBars {
                                    anchors.verticalCenter: parent.verticalCenter
                                    strength: netRow.model.signal
                                }
                                Column {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: parent.width - 80
                                    Text {
                                        width: parent.width
                                        elide: Text.ElideRight
                                        textFormat: Text.PlainText
                                        text: netRow.model.ssid
                                        font.pixelSize: 17
                                        font.bold: netRow.model.in_use
                                        color: Theme.c("#1b1f24")
                                    }
                                    Text {
                                        visible: text !== ""
                                        width: parent.width
                                        wrapMode: Text.WordWrap
                                        text: page.wifiNote(netRow.model)
                                        font.pixelSize: 13
                                        color: Theme.c("#5b6670")
                                    }
                                }
                                LockIcon {
                                    visible: netRow.model.secure
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }
                            // A saved network: join it (no password needed), or forget it.
                            Row {
                                visible: netRow.expanded
                                spacing: 12
                                TextButton {
                                    visible: !netRow.model.in_use
                                    text: "Join"
                                    onClicked: { page.openSsid = ""; page.core.wifiConnect(netRow.model.ssid, "") }
                                }
                                TextButton {
                                    text: "Forget"
                                    light: true
                                    onClicked: { page.openSsid = ""; page.core.wifiForget(netRow.model.ssid) }
                                }
                            }
                        }
                    }
                }
            }

            // Advanced, at the bottom of the section, closed until asked for (principle 7). Only
            // with something in it: an advanced setting drawn under its switch instead (Look
            // ahead, Watch width) isn't listed again, and left Boat with an empty Advanced
            //.
            Text {
                visible: page.defs(page.current.prefix, true).some(d => !(page.words[d.key] || {}).dependsOn)
                text: (page.showAdvanced ? "▾ " : "▸ ") + "Advanced"
                font.pixelSize: 16
                color: Theme.c("#5b6670")
                TapHandler { onTapped: page.showAdvanced = !page.showAdvanced }
            }
            Repeater {
                model: page.showAdvanced ? page.defs(page.current.prefix, true) : []
                delegate: settingRow
            }

            Text {
                visible: page.core.settingsError !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                text: page.core.settingsError
                font.pixelSize: 14
                color: Theme.c("#d92d20")
            }
        }
    }

    // ---- One setting: title, help, and the control its kind calls for ----
    // A switch's sub-settings (words "dependsOn", e.g. the boat network's address and port)
    // are drawn inside a shaded panel under it, indented with an orange bar, and only while
    // the switch is on: so it's clear they belong to it.
    Component {
        id: settingRow
        Column {
            id: row
            required property var modelData
            // Sub-settings are drawn inside their switch's panel, not on their own.
            visible: !(page.words[modelData.key] || {}).dependsOn
            width: content.width
            spacing: 10

            SettingBody {
                width: row.width
                def: row.modelData
            }
            Rectangle {
                id: subPanel
                readonly property var subs: page.core.settingsSchema.filter(
                    d => (page.words[d.key] || {}).dependsOn === row.modelData.key)
                visible: subs.length > 0 && page.core.settings[row.modelData.key] === true
                width: row.width
                height: subColumn.implicitHeight + 28
                radius: 10
                color: Theme.c("#e9edf0")
                Rectangle {
                    x: 12
                    anchors.verticalCenter: parent.verticalCenter
                    width: 4
                    height: parent.height - 24
                    radius: 2
                    color: Theme.keep("#ea580c")
                }
                Column {
                    id: subColumn
                    x: 32
                    y: 14
                    width: parent.width - 48
                    spacing: 14
                    Repeater {
                        model: subPanel.subs
                        SettingBody {
                            required property var modelData
                            width: subColumn.width
                            def: modelData
                        }
                    }
                }
            }
        }
    }

    // A setting's title (with Reset when it isn't the default), help, and control.
    component SettingBody: Column {
        id: body
        required property var def
        readonly property var value: page.core.settings[def.key]
        readonly property bool isDefault: JSON.stringify(value) === JSON.stringify(def.default)
        spacing: 6

        Item {
            width: body.width
            height: 24
            Text {
                text: (page.words[body.def.key] || {}).title || body.def.key
                font.pixelSize: 17
                font.bold: true
                color: Theme.c("#1b1f24")
            }
            Text {
                visible: !body.isDefault
                anchors.right: parent.right
                text: "Reset"
                font.pixelSize: 14
                color: Theme.keep("#ea580c")
                TapHandler { onTapped: page.core.resetSetting(body.def.key) }
            }
        }
        Text {
            width: body.width
            wrapMode: Text.WordWrap
            text: (page.words[body.def.key] || {}).help || ""
            visible: text !== ""
            font.pixelSize: 13
            color: Theme.c("#5b6670")
        }
        Loader {
            sourceComponent: body.def.type === "number" && body.def.unit === "" ? entryControl
                           : body.def.type === "text" ? entryControl
                           : body.def.type === "number" ? numberControl
                           : body.def.type === "choice" ? choiceControl
                           : body.def.type === "bool" ? boolControl : null
            property var def: body.def
            property var value: body.value
            property real room: body.width
        }
    }

    // Typed text, or a plain number such as a port. Saved when editing ends (Enter or Done, or
    // moving on). On a touch screen the on-screen keyboard comes up (FR-UI-010), and the page
    // scrolls the field into view above it.
    Component {
        id: entryControl
        Rectangle {
            id: entry
            // The Loader's def and value (Settings' rows): qmllint can't see a Loader's own properties.
            readonly property var def: parent.def // qmllint disable missing-property
            readonly property var value: parent.value // qmllint disable missing-property
            readonly property bool isNumber: def.type === "number"
            // Within whatever holds it (a sub-setting panel is narrower than the page).
            width: isNumber ? 160 : Math.min(420, parent && parent.parent ? parent.parent.width : 420)
            height: 48
            radius: 8
            color: Theme.c("#ffffff")
            border.color: input.activeFocus ? Theme.keep("#ea580c") : Theme.keep("#1e2a33")
            border.width: input.activeFocus ? 2 : 1
            TextInput {
                id: input
                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                verticalAlignment: TextInput.AlignVCenter
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
                clip: true
                selectByMouse: true
                text: entry.value === undefined ? "" : String(entry.value)
                validator: entry.isNumber ? numberCheck : null
                inputMethodHints: entry.isNumber ? Qt.ImhDigitsOnly : Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
                onEditingFinished: page.core.setSetting(entry.def.key, entry.isNumber ? Number(text) : text.trim())
                onActiveFocusChanged: if (activeFocus) page.reveal(entry)
                IntValidator { id: numberCheck; bottom: entry.def.min || 0; top: entry.def.max || 999999 }
            }
        }
    }

    // A number: −, the value in the display unit, +.
    Component {
        id: numberControl
        Row {
            id: numberRow
            readonly property var def: parent.def // qmllint disable missing-property
            readonly property var value: parent.value // qmllint disable missing-property
            spacing: 12
            // Held down, they keep stepping (a 50 ft mast is 50 taps otherwise).
            RoundButton { text: "−"; autoRepeat: true; onClicked: page.app.stepLength(numberRow.def, -1) }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: 110
                horizontalAlignment: Text.AlignHCenter
                font.pixelSize: 20
                font.bold: true
                color: Theme.c("#1b1f24")
                readonly property var def: numberRow.def
                readonly property var value: numberRow.value
                text: page.numberText(def, value)
            }
            RoundButton { text: "+"; autoRepeat: true; onClicked: page.app.stepLength(numberRow.def, 1) }
        }
    }

    // A choice: one button per value, the current one filled; on a second line where they don't
    // fit beside each other (the Pi's small screen).
    Component {
        id: choiceControl
        Flow {
            id: choices
            spacing: 8
            width: parent.room // qmllint disable missing-property
            readonly property var def: parent.def // qmllint disable missing-property
            readonly property var value: parent.value // qmllint disable missing-property
            // Air pressure goes with the temperature until a unit is chosen ("with_temperature"):
            // no button of its own, the unit that gives is the filled one.
            readonly property string following: value === "with_temperature" ? page.app.unitLine("air_pressure").symbol : ""
            Repeater {
                model: choices.def.choices.filter(c => c !== "with_temperature")
                Rectangle {
                    required property var modelData
                    readonly property bool chosen: choices.following !== ""
                                                   ? page.choiceWords[modelData] === choices.following : choices.value === modelData
                    width: Math.max(96, label.implicitWidth + 28)
                    height: 48
                    radius: 8
                    color: chosen ? Theme.c("#1e2a33") : Theme.c("#ffffff")
                    border.color: Theme.c("#1e2a33")
                    border.width: 1.5
                    Text {
                        id: label
                        anchors.centerIn: parent
                        text: page.choiceWords[parent.modelData] || parent.modelData
                        font.pixelSize: 16
                        color: parent.chosen ? Theme.c("#ffffff") : Theme.c("#1e2a33")
                    }
                    TapHandler { onTapped: page.core.setSetting(choices.def.key, parent.modelData) }
                }
            }
        }
    }

    // On/off.
    Component {
        id: boolControl
        AppSwitch {
            readonly property var def: parent.def // qmllint disable missing-property
            on: parent.value === true // qmllint disable missing-property
            accessibleName: (page.words[def.key] || {}).title || def.key
            onToggled: page.core.setSetting(def.key, !on)
        }
    }

    // A round − or + button. With autoRepeat, holding it keeps stepping: once after a moment,
    // then about ten times a second.
    // A button with words (About: Copy, Save to a file).
    component TextButton: AppButton {
        // Light: outlined, for the lesser choice (Cancel, Forget).
        property bool light: false
        width: labelWidth + 32
        height: 44
        ink: Theme.c("#1e2a33")
        fill: light ? Theme.c("#ffffff") : Theme.c("#1e2a33")
        textColor: light ? Theme.c("#1e2a33") : Theme.c("white")
        frame: light ? 1.5 : 0
    }

    // One of a few choices, the chosen one filled (as a choice setting's buttons).
    component ChoiceButton: AppButton {
        property bool chosen: false
        width: Math.max(96, labelWidth + 28)
        height: 48
        ink: Theme.c("#1e2a33")
        fill: chosen ? Theme.c("#1e2a33") : Theme.c("#ffffff")
        textColor: chosen ? Theme.c("#ffffff") : Theme.c("#1e2a33")
        Accessible.checkable: true
        Accessible.checked: chosen
    }

    // A labelled text field, for what isn't a setting (a connection's address). `done` on Enter
    // (Done on a touch keyboard), or when its holder calls `commit()`, e.g. as a card closes;
    // not when the focus merely moves (a name would appear later, unasked, when the window
    // loses focus). The page scrolls it above the keyboard.
    component LabelledInput: Column {
        id: labelled
        property string label: ""
        property alias text: field.text
        property bool number: false
        signal done(string text)
        function commit() { done(field.text.trim()) }
        spacing: 4
        Text {
            text: labelled.label
            font.pixelSize: 14
            color: Theme.c("#5b6670")
        }
        Rectangle {
            id: fieldBox
            width: labelled.width
            height: 48
            radius: 8
            color: Theme.c("#ffffff")
            border.color: field.activeFocus ? Theme.keep("#ea580c") : Theme.keep("#1e2a33")
            border.width: field.activeFocus ? 2 : 1
            TextInput {
                id: field
                anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                verticalAlignment: TextInput.AlignVCenter
                font.pixelSize: 17
                color: Theme.c("#1b1f24")
                clip: true
                selectByMouse: true
                validator: labelled.number ? portCheck : null
                inputMethodHints: labelled.number ? Qt.ImhDigitsOnly : Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText
                onAccepted: { labelled.commit(); focus = false }
                onActiveFocusChanged: if (activeFocus) page.reveal(fieldBox)
                IntValidator { id: portCheck; bottom: 1; top: 65535 }
            }
        }
    }

    // An on/off switch, as the settings' (boolControl), for what isn't a setting.
    component Switch: AppSwitch {}

    // Wi-Fi signal: four rising bars, lit by strength (0-100).
    component WifiBars: Row {
        id: wifiBars
        property int strength: 0
        readonly property int lit: strength >= 75 ? 4 : strength >= 50 ? 3 : strength >= 25 ? 2 : strength > 0 ? 1 : 0
        spacing: 3
        Repeater {
            model: 4
            Rectangle {
                required property int index
                anchors.bottom: parent.bottom
                width: 6
                height: 6 + index * 5
                radius: 1.5
                color: index < wifiBars.lit ? Theme.c("#1e2a33") : Theme.c("#c3cbd2")
            }
        }
    }

    // A padlock: the network needs a password.
    component LockIcon: Item {
        width: 16; height: 20
        Rectangle {
            anchors { horizontalCenter: parent.horizontalCenter; top: parent.top }
            width: 11; height: 12; radius: 5.5
            color: "transparent"
            border.color: Theme.c("#5b6670")
            border.width: 2
        }
        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width; height: 11; radius: 2
            color: Theme.c("#5b6670")
        }
    }

    // ---- "Wrong network?": what keeping or forgetting the boat network means ----
    Rectangle {
        id: forgetDialog
        visible: false
        anchors.fill: parent
        z: 10
        color: Theme.keep("#66000000")
        readonly property string boat: (page.core.network || {}).boat_wifi || ""
        MouseArea { anchors.fill: parent }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(520, parent.width - 32)
            height: forgetCol.implicitHeight + 40
            radius: 12
            color: Theme.c("#ffffff")
            Column {
                id: forgetCol
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
                spacing: 14
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    text: "Is “" + forgetDialog.boat + "” the wrong network?"
                    font.pixelSize: 20
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    lineHeight: 1.2
                    font.pixelSize: 15
                    color: Theme.c("#1b1f24")
                    text: "The “" + forgetDialog.boat + "” Wi-Fi is currently set as your boat network. "
                          + "If this is incorrect, then disconnect it."
                }
                Column {
                    width: parent.width
                    spacing: 2
                    Text {
                        text: "Disconnect"
                        font.pixelSize: 15
                        font.bold: true
                        color: Theme.c("#1b1f24")
                    }
                    Text {
                        width: parent.width
                        wrapMode: Text.WordWrap
                        lineHeight: 1.2
                        font.pixelSize: 14
                        color: Theme.c("#5b6670")
                        text: "Connections to devices on the network stop, and wait until you make a network your "
                              + "boat network again. Your connections are kept, and a GPS plugged in by USB keeps working."
                    }
                }
                Row {
                    anchors.right: parent.right
                    spacing: 12
                    TextButton {
                        text: "Cancel"
                        light: true
                        onClicked: forgetDialog.visible = false
                    }
                    TextButton {
                        text: "Disconnect"
                        onClicked: { page.core.resetSetting("connections.boat_wifi"); forgetDialog.visible = false }
                    }
                }
            }
        }
    }

    // ---- Joining a network that needs a password: at the top, above the keyboard ----
    Rectangle {
        id: joinPanel
        visible: page.joinSsid !== ""
        anchors.fill: parent
        z: 10
        color: Theme.keep("#66000000")
        onVisibleChanged: {
            password.text = ""
            showPassword.on = false
            if (visible) password.forceActiveFocus()
        }
        function join() {
            if (password.text.length < 8) return
            page.core.wifiConnect(page.joinSsid, password.text)
            password.text = ""
            password.focus = false
            page.joinSsid = ""
        }
        // Taps around the card don't reach the page behind.
        MouseArea { anchors.fill: parent }
        Rectangle {
            anchors { top: parent.top; topMargin: 20; horizontalCenter: parent.horizontalCenter }
            width: Math.min(520, parent.width - 32)
            height: joinCol.implicitHeight + 40
            radius: 12
            color: Theme.c("#ffffff")
            Column {
                id: joinCol
                anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
                spacing: 14
                Text {
                    width: parent.width
                    elide: Text.ElideRight
                    text: "Join “" + page.joinSsid + "”"
                    font.pixelSize: 20
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Text {
                    width: parent.width
                    wrapMode: Text.WordWrap
                    text: "Type the network's password. It's kept on this plotter, so you only type it once."
                    font.pixelSize: 14
                    color: Theme.c("#5b6670")
                }
                Rectangle {
                    width: parent.width
                    height: 50
                    radius: 8
                    color: Theme.c("#ffffff")
                    border.color: password.activeFocus ? Theme.keep("#ea580c") : Theme.keep("#1e2a33")
                    border.width: password.activeFocus ? 2 : 1
                    TextInput {
                        id: password
                        anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                        verticalAlignment: TextInput.AlignVCenter
                        font.pixelSize: 19
                        color: Theme.c("#1b1f24")
                        clip: true
                        echoMode: showPassword.on ? TextInput.Normal : TextInput.Password
                        inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText | Qt.ImhSensitiveData
                        property string doneText: "Join"
                        onAccepted: joinPanel.join()
                    }
                }
                Row {
                    spacing: 12
                    Switch { id: showPassword; accessibleName: "Show password"; onToggled: on = !on }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Show password"
                        font.pixelSize: 15
                        color: Theme.c("#1b1f24")
                    }
                }
                Text {
                    visible: password.text.length > 0 && password.text.length < 8
                    text: "A Wi-Fi password has at least 8 characters."
                    font.pixelSize: 13
                    color: Theme.c("#5b6670")
                }
                Row {
                    spacing: 12
                    TextButton { text: "Join"; enabled: password.text.length >= 8; onClicked: joinPanel.join() }
                    TextButton {
                        text: "Cancel"
                        light: true
                        onClicked: { password.focus = false; page.joinSsid = "" }
                    }
                }
            }
        }
    }

    component RoundButton: Rectangle {
        id: button
        property alias text: glyph.text
        property bool autoRepeat: false
        // Steps made by holding; a tap after them isn't another step.
        property int repeats: 0
        signal clicked()
        width: 52; height: 52; radius: 26
        color: Theme.c("#1e2a33")
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: glyph.text === "+" ? "More" : "Less"
        Accessible.onPressAction: button.clicked()
        Keys.onSpacePressed: button.clicked()
        Keys.onReturnPressed: button.clicked()
        Keys.onEnterPressed: button.clicked()
        Text { id: glyph; anchors.centerIn: parent; color: Theme.c("white"); font.pixelSize: 26 }
        Rectangle {
            anchors { fill: parent; margins: -4 }
            radius: 30
            visible: button.activeFocus
            color: "transparent"
            border.width: 2
            border.color: Theme.keep("#2563eb")
        }
        TapHandler {
            // The press is this button's alone: with the default policy a tap also reaches what
            // lies behind the dialog. Within its bounds, so sliding off it stops the repeat.
            gesturePolicy: TapHandler.WithinBounds
            onPressedChanged: {
                if (pressed) {
                    button.repeats = 0
                    if (button.autoRepeat) holdTimer.start()
                } else {
                    holdTimer.stop()
                }
            }
            onTapped: if (button.repeats === 0) button.clicked()
        }
        Timer {
            id: holdTimer
            interval: button.repeats === 0 ? 450 : 90
            repeat: true
            onTriggered: { button.repeats++; button.clicked() }
        }
    }

    // One alarm (Settings, Alarms): its name and switch, what it does, why it can't warn now
    // (`note`, only while it's on), its values and Adjust (none for the rescue beacons).
    component AlarmSetting: Rectangle {
        id: card
        property string key
        property string note: ""
        property string values: ""
        property var adjust: []
        readonly property bool on: page.core.settings[key] !== false
        readonly property string title: (page.words[key] || {}).title || key
        width: parent ? parent.width : 0
        height: cardColumn.implicitHeight + 28
        radius: 10
        color: Theme.c("#ffffff")
        Column {
            id: cardColumn
            x: 14; y: 14
            width: card.width - 28
            spacing: 8
            Item {
                width: cardColumn.width
                height: 36
                Text {
                    anchors { left: parent.left; right: cardSwitch.left; rightMargin: 12; verticalCenter: parent.verticalCenter }
                    text: card.title
                    elide: Text.ElideRight
                    font.pixelSize: 17
                    font.bold: true
                    color: Theme.c("#1b1f24")
                }
                Rectangle {
                    id: cardSwitch
                    anchors.right: parent.right
                    width: 64; height: 36; radius: 18
                    color: card.on ? Theme.keep("#ea580c") : Theme.keep("#c3cbd2")
                    Rectangle {
                        x: card.on ? parent.width - width - 4 : 4
                        anchors.verticalCenter: parent.verticalCenter
                        width: 28; height: 28; radius: 14
                        color: Theme.keep("white")
                    }
                    TapHandler { onTapped: page.core.setSetting(card.key, !card.on) }
                }
            }
            Text {
                width: cardColumn.width
                wrapMode: Text.WordWrap
                text: (page.words[card.key] || {}).help || ""
                font.pixelSize: 14
                color: Theme.c("#5b6670")
            }
            Rectangle {
                visible: card.on && card.note !== ""
                width: cardColumn.width
                height: noteText.implicitHeight + 16
                radius: 8
                color: Theme.c("#fdf0c4")
                Text {
                    id: noteText
                    x: 10; y: 8
                    width: parent.width - 20
                    wrapMode: Text.WordWrap
                    text: card.note
                    font.pixelSize: 14
                    color: Theme.c("#3d2d00")
                }
            }
            Text {
                visible: card.values !== ""
                text: card.values
                font.pixelSize: 15
                color: card.on ? Theme.c("#1b1f24") : Theme.c("#5b6670")
            }
            TextButton {
                visible: card.adjust.length > 0
                text: "Adjust"
                light: true
                onClicked: page.startAdjust(card.title, card.adjust)
            }
        }
    }

    // Adjust: an alarm's numbers, with a picture of what they mean; Save keeps them, Cancel or a
    // tap outside drops them.
    Rectangle {
        id: adjustDialog
        visible: page.adjusting.length > 0
        anchors.fill: parent
        z: 50
        color: Theme.keep("#66000000")
        MouseArea {
            anchors.fill: parent
            preventStealing: true
            onClicked: page.adjusting = []
            onWheel: wheel => wheel.accepted = true
        }
        Rectangle {
            anchors.centerIn: parent
            width: Math.min(480, parent.width - 32)
            height: Math.min(parent.height - 32, adjustColumn.implicitHeight + 40)
            radius: 16
            color: Theme.c("#ffffff")
            MouseArea { anchors.fill: parent; preventStealing: true; onWheel: wheel => wheel.accepted = true }
            Flickable {
                anchors.fill: parent
                clip: true
                contentHeight: adjustColumn.implicitHeight + 40
                interactive: contentHeight > height
                boundsBehavior: Flickable.StopAtBounds
                Column {
                    id: adjustColumn
                    x: 20; y: 20
                    width: parent.width - 40
                    spacing: 16
                    Text { text: page.adjustTitle; font.pixelSize: 20; font.bold: true; color: Theme.c("#1b1f24") }
                    AlarmPicture {
                        // Left out on a short screen (the Pi's 7"), where the numbers come first.
                        visible: page.height >= 560
                        width: parent.width
                        ships: page.adjusting.includes("alarms.ships_distance")
                    }
                    Repeater {
                        model: page.adjusting
                        Column {
                            id: stepRow
                            required property string modelData
                            readonly property var def: page.schemaDef(modelData)
                            width: adjustColumn.width
                            spacing: 6
                            Text {
                                text: (page.words[parent.modelData] || {}).title || parent.modelData
                                font.pixelSize: 17; font.bold: true; color: Theme.c("#1b1f24")
                            }
                            Text {
                                width: parent.width
                                wrapMode: Text.WordWrap
                                text: (page.words[parent.modelData] || {}).help || ""
                                font.pixelSize: 14
                                color: Theme.c("#5b6670")
                            }
                            Row {
                                spacing: 12
                                RoundButton { text: "−"; autoRepeat: true; onClicked: page.stepDraft(parent.parent.modelData, -1) }
                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: 120
                                    horizontalAlignment: Text.AlignHCenter
                                    font.pixelSize: 20
                                    font.bold: true
                                    color: Theme.c("#1b1f24")
                                    text: stepRow.def ? page.numberText(stepRow.def, page.draft[stepRow.modelData] ?? 0) : ""
                                }
                                RoundButton { text: "+"; autoRepeat: true; onClicked: page.stepDraft(parent.parent.modelData, 1) }
                            }
                        }
                    }
                    Row {
                        spacing: 10
                        TextButton { text: "Save"; onClicked: page.saveAdjust() }
                        TextButton { text: "Cancel"; light: true; onClicked: page.adjusting = [] }
                    }
                }
            }
        }
    }

    // What an alarm's numbers mean, drawn (as on Android): for ships, the distance around the
    // boat a ship's path comes inside; for dangers ahead, the water watched ahead, a rock in it.
    // In the chart's colors.
    component AlarmPicture: Canvas {
        id: pic
        property bool ships: false
        // Redrawn when the colors change (Day, Dusk, Night).
        readonly property string palette: Theme.palette
        height: width * 130 / 328
        onShipsChanged: requestPaint()
        onPaletteChanged: requestPaint()
        onWidthChanged: requestPaint()
        onPaint: {
            const g = getContext("2d")
            const u = width / 328
            g.reset()
            g.save()
            g.beginPath()
            g.roundedRect(0, 0, width, height, 12, 12)
            g.clip()
            g.fillStyle = Theme.keep("#cfe2f1")
            g.fillRect(0, 0, width, height)
            // The boat's arrow, its bow at (x, y), pointing up.
            function boat(x, y, color, turn) {
                g.save()
                if (turn) {
                    g.translate(x * u, (y + 18) * u)
                    g.rotate(turn * Math.PI / 180)
                    g.translate(-x * u, -(y + 18) * u)
                }
                g.beginPath()
                g.moveTo(x * u, y * u)
                g.lineTo((x + 13) * u, (y + 36) * u)
                g.lineTo(x * u, (y + 28) * u)
                g.lineTo((x - 13) * u, (y + 36) * u)
                g.closePath()
                g.fillStyle = color
                g.fill()
                g.restore()
            }
            g.setLineDash([6, 5])
            if (ships) {
                g.strokeStyle = Theme.keep("#ea580c")
                g.lineWidth = 2.5 * u
                g.beginPath()
                g.arc(110 * u, 70 * u, 44 * u, 0, 2 * Math.PI)
                g.stroke()
                boat(110, 48, Theme.keep("#e0201b"), 0)
                // A ship coming in from the right, its path passing inside.
                g.strokeStyle = Theme.keep("#1e2a33")
                g.beginPath()
                g.moveTo(236 * u, 46 * u)
                g.lineTo(126 * u, 84 * u)
                g.stroke()
                g.setLineDash([])
                boat(250, 22, Theme.keep("#1e2a33"), -110)
            } else {
                g.fillStyle = Theme.keep("#e4d5a3")
                g.beginPath()
                g.moveTo(256 * u, 0)
                g.bezierCurveTo(240 * u, 40 * u, 290 * u, 70 * u, 266 * u, 130 * u)
                g.lineTo(328 * u, 130 * u)
                g.lineTo(328 * u, 0)
                g.closePath()
                g.fill()
                g.globalAlpha = 0.12
                g.fillStyle = Theme.keep("#ea580c")
                g.fillRect(76 * u, 42 * u, 160 * u, 46 * u)
                g.globalAlpha = 1
                g.strokeStyle = Theme.keep("#ea580c")
                g.lineWidth = 2 * u
                g.strokeRect(76 * u, 42 * u, 160 * u, 46 * u)
                g.setLineDash([])
                boat(56, 47, Theme.keep("#e0201b"), 90)
                // A rock in the way.
                g.strokeStyle = Theme.keep("#e0201b")
                g.lineWidth = 2.5 * u
                g.beginPath()
                g.arc(200 * u, 60 * u, 9 * u, 0, 2 * Math.PI)
                g.stroke()
                g.strokeStyle = Theme.keep("#1e2a33")
                g.lineWidth = 2 * u
                g.beginPath()
                g.moveTo(195 * u, 60 * u); g.lineTo(205 * u, 60 * u)
                g.moveTo(200 * u, 55 * u); g.lineTo(200 * u, 65 * u)
                g.stroke()
            }
            g.restore()
        }
    }
}
