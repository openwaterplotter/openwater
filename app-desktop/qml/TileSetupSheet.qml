// Setting up a tile, new or tapped (`page.tileDraft`): what it shows and how, by its kind, with
// Save and Cancel (Save puts it on the dashboard; closing it discards the changes). Bars tiles
// and the chart have their own (BarsSheet, ChartTileSheet).
import QtQuick
import "DashLayout.js" as L

SheetDialog {
    id: root
    required property var page
    visible: page.tileDraft !== null && page.tileDraft.path !== "" && !page.choosingValue && !page.draftBars && !page.zonePicking
    title: page.draftTimer ? "Timer" : page.draftTideMore ? page.simpleTiles[page.tileDraft.type][0] : page.draftWind ? "Wind" : page.draftPosition ? "Position" : page.draftTide ? "Tide" : page.draftAnchor ? "Anchor alarm"
         : page.draftClock ? "Clock" : page.draftSun ? "Sunrise and sunset" : page.draftSunMore ? page.simpleTiles[page.tileDraft.type][0] : page.draftMoon ? "Moon"
         : page.draftEngine ? "Engine" : page.draftBattery ? "Battery" : page.draftPlotter ? "This plotter" : page.draftText ? "Text" : page.draftImage ? "Picture"
         : page.draftDirection ? "Direction" : page.draftPercent ? "Percentage" : "Number"
    closeX: true
    onDismissed: page.cancelDraft()
    Column {
        width: parent.width
        spacing: 14
        Column {
            visible: !page.draftFixed
            width: parent.width
            spacing: 6
            Text { text: "Shows"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Rectangle {
                width: parent.width
                height: shows.height + 22
                radius: 8
                color: Theme.c("#f1f4f6")
                Column {
                    id: shows
                    anchors { left: parent.left; leftMargin: 14; right: parent.right; rightMargin: 90; verticalCenter: parent.verticalCenter }
                    spacing: 2
                    Text {
                        width: parent.width
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        text: page.tileDraft && page.tileDraft.name || ""
                        font.pixelSize: 17
                        color: Theme.c("#1b1f24")
                    }
                    SourceLine {
                        width: parent.width
                        value: page.tileDraft ? page.core.boatValues.find(v => v.path === page.tileDraft.path) : undefined
                        named: page.signalkNames
                    }
                    SignalKPath { width: parent.width; paths: page.tileDraft ? [page.tileDraft.path] : [] }
                }
                Text {
                    anchors { right: parent.right; rightMargin: 14; verticalCenter: parent.verticalCenter }
                    text: "Change"
                    font.pixelSize: 16
                    font.bold: true
                    color: Theme.keep("#1d4ed8")
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: page.choosingValue = true
                }
            }
        }
        // The ETA's route point; the timer's length.
        StyleChoice {
            page: root.page
            visible: page.draftEta
            width: parent.width
            title: "When the boat gets to"
            choices: [{ "id": "final", "text": "The end of the route" }, { "id": "next", "text": "The next route point" }]
            chosen: page.draftEta && page.tileDraft.shape === "next" ? "next" : "final"
            onPicked: (id) => page.setDraft("shape", id)
        }
        StyleChoice {
            page: root.page
            visible: page.draftTimer
            width: parent.width
            title: "Counts down from"
            choices: [1, 3, 5, 10, 15, 30, 60].map(m => ({ "id": String(m * 60), "text": m < 60 ? m + " min" : "1 hour" }))
            chosen: page.draftTimer ? String(page.tileDraft.seconds || 300) : ""
            onPicked: (id) => page.setDraft("seconds", Number(id))
        }
        // An image tile's picture: chosen or changed, then framed in a tile of its shape.
        BarButton {
            visible: page.draftImage
            text: page.draftImage && page.tileDraft.picture ? "Change picture" : "Choose a picture"
            onClicked: { page.pictureFor = "tile"; picturePicker.pick() }
        }
        PictureFraming {
            visible: page.draftImage && !!page.tileDraft.picture
            width: parent.width
            aspect: page.draftImage ? page.draftAspect : 1
            source: page.draftImage ? page.pictureUrl(page.tileDraft.picture) : ""
            frame: page.draftImage ? page.frameOf(page.tileDraft.frame, 0) : [0, 0.5, 0.5]
            caption: page.draftImage ? page.tileDraft.label : ""
            onFramed: (f) => page.setDraft("frame", f)
        }
        // A text tile's message: several lines; Save is the button.
        Column {
            visible: page.draftText
            width: parent.width
            spacing: 6
            Text { text: "Message"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Rectangle {
                width: parent.width
                height: Math.max(110, Math.min(220, messageInput.contentHeight + 24))
                radius: 8
                color: Theme.c("#ffffff")
                border.color: messageInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
                border.width: messageInput.activeFocus ? 2 : 1
                clip: true
                TextEdit {
                    id: messageInput
                    anchors { fill: parent; margins: 12 }
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    wrapMode: TextEdit.Wrap
                    selectByMouse: true
                    textFormat: TextEdit.PlainText
                    text: page.draftText ? page.tileDraft.text : ""
                    // Only what the user types goes back (setting it from the draft doesn't).
                    onTextChanged: if (activeFocus && page.draftText && text !== page.tileDraft.text)
                                       page.setDraft("text", text.slice(0, 500))
                }
                Text {
                    visible: messageInput.text === ""
                    anchors { left: parent.left; top: parent.top; margins: 12 }
                    text: "Type what the tile should say"
                    font.pixelSize: 17
                    color: Theme.c("#8c96a0")
                }
            }
        }
        // Left, centered or right, as Style's.
        AlignChoice {
            visible: page.draftText
            title: "Alignment"
            chosen: page.draftText && ["left", "right"].indexOf(page.tileDraft.shape) >= 0 ? page.tileDraft.shape : "center"
            onPicked: (id) => page.setDraft("shape", id)
        }
        // Its size: as large as fits, or one chosen (a heading over a group of tiles, a
        // dashboard's title, notes).
        StyleChoice {
            page: root.page
            visible: page.draftText
            width: parent.width
            title: "Text size"
            choices: [{ "id": "fit", "text": "Best fit" }, { "id": "set", "text": "Choose" }]
            chosen: page.draftText && page.tileDraft.size > 0 ? "set" : "fit"
            onPicked: (id) => page.setDraft("size", id === "set" ? (page.tileDraft.size > 0 ? page.tileDraft.size : 28) : 0)
        }
        // Without a box: a heading or title straight on the dashboard.
        StyleChoice {
            page: root.page
            visible: page.draftText
            width: parent.width
            title: "Box"
            note: "None: no border or background, the words on the dashboard itself."
            choices: [{ "id": "box", "text": "Show" }, { "id": "none", "text": "None" }]
            chosen: page.draftText && page.tileDraft.box === false ? "none" : "box"
            onPicked: (id) => page.setDraft("box", id === "box")
        }
        StyleSlider {
            page: root.page
            visible: page.draftText && page.tileDraft.size > 0
            width: parent.width
            title: "Size"
            low: 12
            high: 120
            value: page.draftText && page.tileDraft.size > 0 ? page.tileDraft.size : 28
            onMoved: (v) => page.setDraft("size", Math.round(v))
        }
        Column {
            width: parent.width
            spacing: 6
            Text { text: page.draftText ? "Heading (optional)" : page.draftImage ? "Caption (optional)" : "Label"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Rectangle {
                width: parent.width
                height: 48
                radius: 8
                color: Theme.c("#ffffff")
                border.color: percentLabelInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
                border.width: percentLabelInput.activeFocus ? 2 : 1
                TextInput {
                    id: percentLabelInput
                    anchors { fill: parent; leftMargin: 12; rightMargin: 12 }
                    verticalAlignment: TextInput.AlignVCenter
                    font.pixelSize: 17
                    color: Theme.c("#1b1f24")
                    clip: true
                    selectByMouse: true
                    maximumLength: 40
                    property string doneText: "Save"
                    text: page.tileDraft && page.tileDraft.label || ""
                    onTextEdited: page.setDraft("label", text)
                    onAccepted: page.saveDraft()
                }
                Text {
                    visible: percentLabelInput.text === ""
                    anchors { left: parent.left; leftMargin: 12; verticalCenter: parent.verticalCenter }
                    // What the label is when left empty.
                    text: page.draftWind ? (page.tileDraft.source === "both" || page.tileDraft.shape === "compass" ? "Wind" : page.tileDraft.source === "true" ? "True wind" : "Apparent wind")
                                         : page.draftPosition && page.shortLabels ? "POS"
                                         : page.draftEngine || page.draftBattery ? page.tileDraft.name
                                         : page.tileDraft && page.tileDraft.name || ""
                    font.pixelSize: 17
                    color: Theme.c("#8c96a0")
                }
            }
        }
        StyleChoice {
            page: root.page
            visible: page.draftGaugeable
            width: parent.width
            title: "Show as"
            pictureType: "gauge"
            sample: page.draftSample
            choices: [{ "id": "", "text": "Number" }, { "id": "half", "text": "Half dial" }, { "id": "dial", "text": "Dial" },
                      { "id": "graph", "text": "Graph" }]
            chosen: page.draftGaugeable && page.tileDraft.shape ? page.tileDraft.shape : ""
            onPicked: (id) => page.setDraft("shape", id)
        }
        // A graph: how often a point is taken, and so how far back the line goes.
        StyleChoice {
            page: root.page
            visible: page.draftGaugeable && page.tileDraft.shape === "graph"
            width: parent.width
            title: "A point every"
            note: {
                const e = page.tileDraft && page.tileDraft.every ? page.tileDraft.every : 10
                const s = page.graphPoints * e
                return "Up to the last " + (s < 3600 ? Math.round(s / 60) + " minutes" : s / 3600 + " hours")
                       + ", from when the app started. Each point is the average over its time."
            }
            choices: [{ "id": "1", "text": "Second" }, { "id": "10", "text": "10 seconds" },
                      { "id": "30", "text": "30 seconds" }, { "id": "60", "text": "Minute" }]
            chosen: String(page.tileDraft && page.tileDraft.every ? page.tileDraft.every : 10)
            onPicked: (id) => page.setDraft("every", Number(id))
        }
        // The number with the line: above it, in front of it filled, or none.
        StyleChoice {
            page: root.page
            visible: page.draftGaugeable && page.tileDraft.shape === "graph"
            width: parent.width
            title: "Number"
            choices: [{ "id": "above", "text": "Above" }, { "id": "over", "text": "Over the line" }, { "id": "none", "text": "None" }]
            chosen: page.tileDraft && page.tileDraft.number ? page.tileDraft.number : "above"
            onPicked: (id) => page.setDraft("number", id)
        }
        // How many points across: as many as suit the tile's width, or a number.
        StyleChoice {
            page: root.page
            visible: page.draftGaugeable && page.tileDraft.shape === "graph"
            width: parent.width
            title: "Points shown"
            note: {
                const e = page.tileDraft && page.tileDraft.every ? page.tileDraft.every : 10
                const n = page.tileDraft && page.tileDraft.points > 0 ? page.tileDraft.points : 0
                if (n === 0) return "Best fit: about one point for every 4 pixels across the tile."
                const s = n * e
                return "The line shows the last " + (s < 3600 ? Math.round(s / 60) + " minutes" : (s / 3600) + " hours") + "."
            }
            choices: [{ "id": "0", "text": "Best fit" }, { "id": "60", "text": "60" }, { "id": "120", "text": "120" },
                      { "id": "360", "text": "360" }, { "id": "720", "text": "720" }]
            chosen: String(page.tileDraft && page.tileDraft.points > 0 ? page.tileDraft.points : 0)
            onPicked: (id) => page.setDraft("points", Number(id))
        }
        // The needle's scale and its colored bands, in the user's units.
        Column {
            visible: page.draftNeedle
            width: parent.width
            spacing: 8
            Text { text: "Scale"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Row {
                spacing: 8
                NumberBox { value: page.draftScale ? page.draftScale.lo : 0; onEdited: (v) => page.setDraft("lo", v) }
                Text { anchors.verticalCenter: parent.verticalCenter; text: "to"; font.pixelSize: 16; color: Theme.c("#1b1f24") }
                NumberBox { value: page.draftScale ? page.draftScale.hi : 0; onEdited: (v) => page.setDraft("hi", v) }
                Text { anchors.verticalCenter: parent.verticalCenter; text: page.draftScale ? page.draftScale.unit : ""; font.pixelSize: 15; color: Theme.c("#5b6670") }
            }
            Text { text: "Colored bands"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Repeater {
                model: page.draftScale ? page.draftScale.bands : []
                Row {
                    id: bandRow
                    required property var modelData
                    required property int index
                    spacing: 8
                    // The band's color: a tap gives the next one.
                    Rectangle {
                        width: 86; height: 44; radius: 8
                        color: page.bandColour(bandRow.modelData.c)
                        Text {
                            anchors.centerIn: parent
                            text: bandRow.modelData.c === "red" ? "Red" : bandRow.modelData.c === "yellow" ? "Yellow" : "Green"
                            font.pixelSize: 16
                            font.bold: true
                            color: bandRow.modelData.c === "yellow" ? Theme.keep("#1b1f24") : Theme.keep("#ffffff")
                        }
                        TapHandler {
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: page.setBand(bandRow.index, "c", { "green": "yellow", "yellow": "red", "red": "green" }[bandRow.modelData.c] || "green")
                        }
                    }
                    NumberBox { value: bandRow.modelData.lo; onEdited: (v) => page.setBand(bandRow.index, "lo", v) }
                    Text { anchors.verticalCenter: parent.verticalCenter; text: "to"; font.pixelSize: 16; color: Theme.c("#1b1f24") }
                    NumberBox { value: bandRow.modelData.hi; onEdited: (v) => page.setBand(bandRow.index, "hi", v) }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Remove"
                        font.pixelSize: 16
                        font.bold: true
                        color: Theme.keep("#b42318")
                        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: page.removeBand(bandRow.index) }
                    }
                }
            }
            BarButton {
                visible: page.draftScale && page.draftScale.bands.length < 5
                text: "Add a band"
                onClicked: page.addBand()
            }
        }
        // Either or both (top speed, or the shallowest depth).
        StyleChoice {
            page: root.page
            // A graph shows its own highest and lowest.
            visible: page.draftRangeable && page.tileDraft.shape !== "graph"
            width: parent.width
            title: "Show min and max"
            note: "Since the app started. To start again, tap the dashboard, then the reset button."
            choices: [{ "id": "", "text": "None" }, { "id": "low", "text": "Min" },
                      { "id": "high", "text": "Max" }, { "id": "both", "text": "Both" }]
            chosen: page.tileDraft && page.tileDraft.minmax ? page.tileDraft.minmax : ""
            onPicked: (id) => page.setDraft("minmax", id)
        }
        StyleChoice {
            page: root.page
            visible: page.draftWind
            width: parent.width
            title: "Show as"
            pictureType: "wind"
            choices: [{ "id": "dial", "text": "Dial" }, { "id": "boat", "text": "Boat" }, { "id": "half", "text": "Half dial" },
                      { "id": "strip", "text": "Strip" }, { "id": "big", "text": "Big" }, { "id": "compass", "text": "Compass" }]
            chosen: page.tileDraft && page.tileDraft.shape ? page.tileDraft.shape : "dial"
            onPicked: (id) => page.setDraft("shape", id)
        }
        StyleChoice {
            page: root.page
            // The compass shows both winds.
            visible: page.draftWind && page.tileDraft.shape !== "compass"
            width: parent.width
            title: "Wind"
            choices: [{ "id": "apparent", "text": "Apparent" }, { "id": "true", "text": "True" }, { "id": "both", "text": "Both" }]
            chosen: page.tileDraft && page.tileDraft.source ? page.tileDraft.source : "apparent"
            onPicked: (id) => page.setDraft("source", id)
        }
        StyleChoice {
            page: root.page
            visible: page.draftEngine || page.draftBattery
            width: parent.width
            title: page.draftEngine ? "Engine" : "Battery"
            choices: page.draftEngine ? page.unitChoices("engine") : page.draftBattery ? page.unitChoices("battery") : []
            chosen: page.tileDraft && page.tileDraft.source ? page.tileDraft.source : ""
            onPicked: (id) => page.chooseUnit(page.draftEngine ? "engine" : "battery", id)
        }
        // The engine's rows: tap to show or hide each.
        Column {
            visible: page.draftEngine
            width: parent.width
            spacing: 6
            Text { text: "Shows"; font.pixelSize: 15; color: Theme.c("#5b6670") }
            Flow {
                width: parent.width
                spacing: 8
                Repeater {
                    model: page.partChoices()
                    BarButton {
                        required property var modelData
                        text: modelData.label
                        filled: page.draftEngine && (page.tileDraft.paths || []).indexOf(modelData.id) >= 0
                        onClicked: page.togglePart(modelData.id)
                    }
                }
            }
        }
        LevelField {
            visible: page.draftEngine && (page.tileDraft.paths || []).indexOf("revolutions") >= 0
            width: parent.width
            title: "Red line"
            unit: "rpm"
            low: 1000
            high: 6000
            step: 50
            value: page.draftEngine ? page.tileDraft.redline : 3600
            onEdited: (v) => page.setDraft("redline", v)
        }
        StyleChoice {
            page: root.page
            visible: page.draftBattery
            width: parent.width
            title: "Show as"
            pictureType: "battery"
            choices: [{ "id": "ring", "text": "Ring" }, { "id": "rows", "text": "Rows" }]
            chosen: page.draftBattery && page.tileDraft.shape ? page.tileDraft.shape : "ring"
            onPicked: (id) => page.setDraft("shape", id)
        }
        LevelField {
            visible: page.draftBattery
            width: parent.width
            title: "Low charge"
            value: page.draftBattery ? page.tileDraft.lowCharge ?? 50 : 50
            onEdited: (v) => page.setDraft("lowCharge", v)
        }
        SignalKPath {
            visible: page.draftEngine || page.draftBattery
            width: parent.width
            paths: page.draftEngine ? (page.tileDraft.paths || []).map(p => page.tileDraft.path + "." + p)
                 : page.draftBattery ? ["voltage", "current", "capacity.stateOfCharge", "capacity.timeRemaining"].map(p => page.tileDraft.path + "." + p)
                 : []
        }
        StyleChoice {
            page: root.page
            visible: page.draftPosition
            width: parent.width
            title: "Show as"
            pictureType: "position"
            choices: [{ "id": "dm", "text": "Minutes" }, { "id": "dms", "text": "Seconds" }, { "id": "dd", "text": "Decimal" }]
            chosen: page.draftPosition && page.tileDraft.shape ? page.tileDraft.shape : "dm"
            onPicked: (id) => page.setDraft("shape", id)
        }
        StyleChoice {
            page: root.page
            visible: page.draftTide
            width: parent.width
            title: "Show as"
            pictureType: "tide"
            choices: [{ "id": "number", "text": "Numbers" }, { "id": "curve", "text": "Curve" }]
            chosen: page.draftTide && page.tileDraft.shape ? page.tileDraft.shape : "number"
            onPicked: (id) => page.setDraft("shape", id)
        }
        // The clock's time zone: this device's at first.
        StyleChoice {
            page: root.page
            visible: page.draftClock
            width: parent.width
            title: "Time zone"
            choices: [{ "id": "", "text": "This device" }, { "id": "boat", "text": "Boat's position" },
                      { "id": "utc", "text": "UTC" }, { "id": "pick", "text": "Choose a zone" }]
            readonly property string zone: page.draftClock ? page.tileDraft.shape || "" : ""
            chosen: zone === "" || zone === "boat" || zone === "utc" ? zone : "pick"
            onPicked: (id) => {
                if (id === "pick") page.openZonePicker("shape")
                else page.setDraft("shape", id)
            }
        }
        Text {
            readonly property string zone: page.draftClock ? page.tileDraft.shape || "" : ""
            visible: page.draftClock && zone !== ""
            width: parent.width
            wrapMode: Text.WordWrap
            font.pixelSize: 14
            color: Theme.c("#5b6670")
            text: zone === "boat" ? "From the GPS: the zone where the boat is, ashore or at sea, daylight saving included."
                : zone === "utc" ? "Coordinated Universal Time, as weather and radio use."
                : page.zoneCity(zone) + " (" + zone.replace(/_/g, " ") + ")"
        }
        // The sun's and moon's time zone: the boat's at first.
        StyleChoice {
            page: root.page
            visible: page.draftZoned
            width: parent.width
            title: "Times shown in"
            choices: [{ "id": "boat", "text": "Boat's position" }, { "id": "", "text": "This device" },
                      { "id": "utc", "text": "UTC" }, { "id": "pick", "text": "Choose a zone" }]
            readonly property string zone: page.draftZoned ? page.tileDraft.zone ?? "boat" : "boat"
            chosen: zone === "" || zone === "boat" || zone === "utc" ? zone : "pick"
            onPicked: (id) => {
                if (id === "pick") page.openZonePicker("zone")
                else page.setDraft("zone", id)
            }
        }
        Text {
            readonly property string zone: page.draftZoned ? page.tileDraft.zone ?? "boat" : "boat"
            visible: page.draftZoned && zone !== "" && zone !== "boat" && zone !== "utc"
            width: parent.width
            font.pixelSize: 14
            color: Theme.c("#5b6670")
            text: page.zoneCity(zone) + " (" + zone.replace(/_/g, " ") + ")"
        }
        StyleChoice {
            page: root.page
            visible: page.draftSun
            width: parent.width
            title: "First and last light"
            choices: [{ "id": "", "text": "Not shown" }, { "id": "civil", "text": "Civil" }, { "id": "nautical", "text": "Nautical" }]
            chosen: page.draftSun && page.tileDraft.shape ? page.tileDraft.shape : ""
            onPicked: (id) => page.setDraft("shape", id)
        }
        LevelField {
            visible: page.draftAnchor
            width: parent.width
            title: "Alarm distance from the anchor"
            unit: page.anchorU.symbol
            low: page.anchorFeet ? 20 : 5
            high: page.anchorFeet ? 1000 : 300
            step: page.anchorFeet ? 5 : 1
            value: page.draftAnchor ? page.tileDraft.distance : 30
            onEdited: (v) => page.setDraft("distance", v)
        }
        SwitchRow {
            visible: page.draftAnchor
            width: parent.width
            text: "Show the chart behind the circle"
            detail: "Off: a plain background, which is lighter work for a small computer."
            on: page.draftAnchor && page.tileDraft.chart === true
            onToggled: page.setDraft("chart", !on)
        }
        SignalKPath {
            visible: page.draftPosition || page.draftTide || page.draftAnchor
            width: parent.width
            paths: ["navigation.position"].concat(page.draftAnchor ? ["navigation.headingTrue"] : [])
        }
        StyleChoice {
            page: root.page
            visible: page.draftDirection
            width: parent.width
            title: "Show as"
            pictureType: "direction"
            choices: [{ "id": "card", "text": "Compass card" }, { "id": "rose", "text": "Rose" },
                      { "id": "big", "text": "Big" }, { "id": "tape", "text": "Tape" }]
            chosen: page.tileDraft && page.tileDraft.shape ? page.tileDraft.shape : "rose"
            onPicked: (id) => page.setDraft("shape", id)
        }
        StyleChoice {
            page: root.page
            visible: page.draftDirection
            width: parent.width
            title: "Also show"
            choices: page.alsoChoices
            // What the one chosen is, as the short names alone leave the user guessing.
            note: {
                const a = page.tileDraft && page.tileDraft.also ? page.tileDraft.also : ""
                if (a === "") return ""
                const v = core.boatValues.find(x => x.path === a)
                return v && v.about ? (v.short ? v.short + ": " : "") + v.about : ""
            }
            chosen: page.tileDraft && page.tileDraft.also ? page.tileDraft.also : ""
            onPicked: (id) => page.setDraft("also", id)
        }
        SourceLine {
            readonly property string path: page.draftDirection && page.tileDraft.also ? page.tileDraft.also : ""
            width: parent.width
            value: path !== "" ? page.core.boatValues.find(v => v.path === path) : undefined
            named: page.signalkNames
        }
        SignalKPath {
            visible: page.draftDirection && !!page.tileDraft.also
            width: parent.width
            paths: page.draftDirection ? [page.tileDraft.also] : []
        }
        StyleChoice {
            page: root.page
            visible: page.draftPercent
            width: parent.width
            title: "Show as"
            pictureType: "percent"
            sample: page.draftSample
            choices: [{ "id": "none", "text": "Number" }, { "id": "bar", "text": "Bar" }, { "id": "ring", "text": "Circle" }]
            chosen: page.tileDraft && page.tileDraft.shape ? page.tileDraft.shape : "bar"
            onPicked: (id) => page.setDraft("shape", id)
        }
        StyleChoice {
            page: root.page
            visible: page.draftPercent
            width: parent.width
            title: "Highlight when"
            choices: [{ "id": "none", "text": "Not set" }, { "id": "below", "text": "Below" }, { "id": "above", "text": "Above" }]
            chosen: page.tileDraft && page.tileDraft.side ? page.tileDraft.side : "none"
            onPicked: (id) => page.setDraft("side", id === "none" ? "" : id)
        }
        LevelField {
            visible: page.draftPercent && page.tileDraft.side !== ""
            width: parent.width
            title: "Limit"
            value: page.tileDraft && typeof page.tileDraft.level === "number" ? page.tileDraft.level : 25
            onEdited: (v) => page.setDraft("level", v)
        }
        // The average over the last seconds, for a value that waves swing about (FR-DAT-014). A
        // graph's points are averages already.
        StyleChoice {
            page: root.page
            visible: page.draftAverages
            width: parent.width
            title: "Average over"
            note: page.draftAverages && page.tileDraft.average ? "Waves swing it less. Changes show a little later." : ""
            choices: [0].concat(L.AVERAGES).map(s => ({ "id": String(s), "text": s ? s + " seconds" : "Off" }))
            chosen: String(page.tileDraft && page.tileDraft.average ? page.tileDraft.average : 0)
            onPicked: (id) => page.setDraft("average", Number(id))
        }
        // Who gives each wind: both are on every wind tile, one of them small.
        Column {
            id: windSources
            visible: page.draftWind
            width: parent.width
            spacing: 6
            readonly property var wind: L.trueWind(page.draftWind ? page.core.boatValues : [])
            SourceLine {
                width: parent.width
                about: "Apparent wind"
                value: page.draftWind ? page.core.boatValues.find(v => v.path === "environment.wind.speedApparent") : undefined
                named: page.signalkNames
            }
            SourceLine {
                width: parent.width
                about: windSources.wind.ground ? "True wind over ground" : "True wind"
                value: windSources.wind.speed || windSources.wind.angle
                named: page.signalkNames
            }
        }
        SignalKPath {
            visible: page.draftWind
            width: parent.width
            // What the wind tile reads (its component, windTile): true wind over the water, else
            // over the ground.
            paths: {
                const a = ["environment.wind.angleApparent", "environment.wind.speedApparent"]
                const t = windSources.wind.ground ? ["environment.wind.angleTrueGround", "environment.wind.speedOverGround"]
                                                  : ["environment.wind.angleTrueWater", "environment.wind.speedTrue"]
                const src = page.tileDraft && page.tileDraft.source ? page.tileDraft.source : "apparent"
                // The compass also reads the heading (else the course) to turn its card.
                if (page.tileDraft && page.tileDraft.shape === "compass")
                    return a.concat(t, ["navigation.headingTrue", "navigation.courseOverGroundTrue"])
                return src === "both" ? a.concat(t) : src === "true" ? t.concat(a) : a.concat(t)
            }
        }
        // A note only where it says something the picture doesn't ("remembered for next time"
        // is noticed in use, not understood from reading it).
        Text {
            visible: text !== ""
            width: parent.width
            wrapMode: Text.WordWrap
            text: page.draftPercent ? "Marks the level and turns it red beyond the limit. It doesn't sound an alarm."
                  : page.draftEngine ? "Green is normal, red is danger: the value turns red there. It doesn't sound an alarm."
                  : page.draftBattery ? "The charge turns red below the low charge level. 50 % suits any battery: lead-acid ones shouldn't go lower. Lithium ones can go to 20 %."
                  : page.draftTide ? "Predicted on this device for the tide station nearest the boat, within 50 nm."
                  : page.draftSun ? "Calculated on this device for where the boat is. Civil: light enough to see the horizon and work on deck. Nautical: the horizon is gone."
                  : page.draftSunMore && page.tileDraft.type === "daylight" ? "Calculated on this device for where the boat is. Civil twilight: light enough to see the horizon and work on deck. Nautical: the horizon is gone."
                  : page.draftMoon || page.draftSunMore ? "Calculated on this device for where the boat is."
                  : page.draftEta ? "While following a route, at the boat's speed. Before setting off, the whole route at the cruising speed (Settings → Boat)."
                  : page.draftTimer ? "One timer for the boat: every timer tile and screen counts down the same. At zero it sounds like an alarm."
                  : page.draftTideMore && page.tileDraft.type === "tidetimes" ? "The next highs and lows at the tide station nearest the boat, within 50 nm."
                  : page.draftTideMore && page.tileDraft.type === "current" ? "The current at the place nearest the boat, within 10 nm: which way and how fast it runs, and when it next turns slack or is strongest."
                  : page.draftTideMore && page.tileDraft.type === "tidedepth" ? "The depth sounder's depth. Move the timeline and it shows the depth then: changed by how much the tide will rise or fall, from the nearest station."
                  : page.draftPlotter ? "This device's own state. A ring turns amber from 75 % and red from 90 %; the temperature from 70 °C and 80 °C."
                  : page.draftAnchor ? "The alarm sounds when the boat has been farther than this from the anchor for 3 seconds, or has had no position for a minute. Allow for the length of chain or rode let out. Every anchor tile, and every screen on board, uses the same distance."
                  : ""
            font.pixelSize: 14
            color: Theme.c("#5b6670")
        }
        Row {
            spacing: 10
            BarButton { text: "Save"; filled: true; onClicked: page.saveDraft() }
            BarButton { text: "Cancel"; onClicked: page.cancelDraft() }
        }
    }

    // A number to set, 0 to 100 %: a slider, and the number beside it, which can be typed (Enter
    // sets it; leaving the field without Enter puts the old one back). It only reports a value
    // (`edited`): the dialog holds it until Save.
    // A number typed in (a needle's scale, a band's ends): given as it loses the focus or on Enter
    // (each key would rebuild the bands' rows under the finger).
    component NumberBox: Rectangle {
        id: numberBox
        property real value: 0
        signal edited(real v)
        function shownText() { return String(Math.round(numberBox.value * 100) / 100) }
        width: 96; height: 44
        radius: 8
        color: Theme.c("#ffffff")
        border.color: numberInput.activeFocus ? Theme.keep("#ea580c") : Theme.c("#8c96a0")
        border.width: numberInput.activeFocus ? 2 : 1
        TextInput {
            id: numberInput
            anchors { fill: parent; leftMargin: 8; rightMargin: 8 }
            verticalAlignment: TextInput.AlignVCenter
            horizontalAlignment: TextInput.AlignRight
            font.pixelSize: 17
            color: Theme.c("#1b1f24")
            clip: true
            selectByMouse: true
            inputMethodHints: Qt.ImhFormattedNumbersOnly
            validator: DoubleValidator { notation: DoubleValidator.StandardNotation; locale: "C" }
            property string doneText: "Set"
            // The on-screen keyboard's button at this box's left end, clear of the number.
            readonly property bool keyboardButtonLeft: true
            text: numberBox.shownText()
            function commit() {
                const n = Number(text)
                if (text !== "" && isFinite(n) && n !== numberBox.value) numberBox.edited(n)
            }
            onAccepted: focus = false
            onActiveFocusChanged: {
                if (activeFocus) { text = numberBox.shownText(); selectAll() }
                else { commit(); text = Qt.binding(() => numberBox.shownText()) }
            }
        }
    }
}
