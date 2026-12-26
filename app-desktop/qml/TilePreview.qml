// A picture of a kind of tile for the Add dialog (large buttons with pictures of the
// instruments rather than descriptions): the real tile, drawn with sample
// values at a size it looks right at, scaled to fit, taking no touches. The chart and the
// timeline are small drawings instead (a map or a timeline of its own would be heavy for a menu).
import QtQuick
import "EngineArt.js" as E
import "DashLayout.js" as L

Item {
    id: preview
    property string type: "number"
    // Its look, as a tile's "Show as" ("dial", "strip", "ring"...); "" for the usual one.
    property string shape: ""
    property string palette: "day"
    // The window, for its boat icon and its way of writing times (12- or 24-hour).
    property var window: null
    // The value to draw instead of the sample (a tile's setup): {name, text,
    // unit, value, lo, hi, bands} for a number, {name, fraction, text, unit, side, level} for a
    // percentage, {name, bars} for bars; null for the samples.
    property var sample: null
    readonly property var s: sample
    function hm(h, m) { return window ? window.hmText(h, m) : h + ":" + (m < 10 ? "0" : "") + m }

    // Each picture's own size: as a tile of that kind usually is, wide or square.
    readonly property var sizes: ({ "number": [200, 120], "percent": [200, 120], "bars": [240, 160], "wind": [200, 200],
                                    "direction": [200, 200], "position": [240, 130], "tide": [220, 180], "engine": [260, 150],
                                    "battery": [200, 200], "anchor": [220, 240], "clock": [200, 120], "sun": [240, 150],
                                    "moon": [240, 150], "sunpath": [240, 150], "daylight": [260, 120], "chart": [240, 160], "timeline": [300, 80], "plotter": [260, 170], "text": [220, 130], "image": [200, 160],
                                    "tidetimes": [230, 190], "current": [230, 170], "tidedepth": [200, 120],
                                    "eta": [210, 140], "timer": [200, 200], "follow": [200, 100], "mob": [150, 150], "gauge": [200, 120] })
    // Some looks are wider or squarer than their kind's usual.
    readonly property var shapeSizes: ({ "wind/boat": [200, 210], "wind/half": [270, 180], "wind/strip": [320, 110], "wind/big": [200, 150], "wind/compass": [200, 240],
                                         "direction/big": [200, 150], "direction/tape": [320, 110], "percent/ring": [170, 170],
                                         "battery/rows": [220, 180], "tide/curve": [300, 200],
                                         "gauge/half": [220, 170], "gauge/dial": [200, 200], "gauge/graph": [220, 150] })
    readonly property var natural: shapeSizes[type + "/" + shape] || sizes[type] || [200, 120]
    readonly property real fit: Math.min(width / natural[0], height / natural[1])

    Loader {
        id: loader
        width: preview.natural[0]
        height: preview.natural[1]
        anchors.centerIn: parent
        scale: preview.fit
        enabled: false
        sourceComponent: ({ "number": numberPic, "percent": percentPic, "bars": barsPic, "wind": preview.shape === "compass" ? compassPic : windPic, "direction": directionPic,
                            "position": positionPic, "tide": tidePic, "engine": enginePic, "battery": batteryPic,
                            "anchor": anchorPic, "clock": clockPic, "sun": sunPic, "moon": moonPic, "sunpath": sunPathPic, "daylight": dayNightPic, "chart": chartPic,
                            "timeline": timelinePic, "plotter": plotterPic, "text": textPic, "image": imagePic,
                            "tidetimes": tideTimesPic, "current": currentPic, "tidedepth": tideDepthPic,
                            "eta": etaPic, "timer": timerPic, "follow": followPic, "mob": mobPic,
                            "gauge": preview.shape === "graph" ? graphPic : preview.shape ? gaugePic : voltsPic })[preview.type] || numberPic
    }

    Component {
        id: numberPic
        NumberTile { radius: 10; palette: preview.palette; name: "Speed over ground"; shown: ({ "text": "6.2", "unit": "kn" }) }
    }
    // A number's looks: as a number, or a needle on a half or most of a circle.
    Component {
        id: voltsPic
        NumberTile { radius: 10; palette: preview.palette; name: preview.s ? preview.s.name : "House battery"
                     shown: preview.s ? { "text": preview.s.text, "unit": preview.s.unit } : { "text": "12.6", "unit": "V" } }
    }
    Component {
        id: graphPic
        GraphTile { radius: 10; palette: preview.palette; every: 10; shownPoints: 60
                    name: preview.s ? preview.s.name : "SOG"
                    shown: preview.s ? { "text": preview.s.text, "unit": preview.s.unit } : { "text": "6.2", "unit": "kn" }
                    // A made-up line, around the value chosen when there is one.
                    points: [5.1, 5.3, 5.2, 5.6, 5.9, 6.1, 5.8, 5.7, 6.0, 6.4, 6.6, 6.3, 6.1, 6.2, 6.5, 6.8, 6.6, 6.4, 6.2, 6.0,
                             5.9, 6.1, 6.3, 6.2, 6.0, 5.8, 5.9, 6.2, 6.4, 6.2]
                            .map(p => preview.s && isFinite(preview.s.value) && preview.s.value !== 0 ? p / 6.2 * preview.s.value : p) }
    }
    Component {
        id: gaugePic
        GaugeTile { radius: 10; palette: preview.palette; shape: preview.shape
                    name: preview.s ? preview.s.name : "House battery"
                    value: preview.s ? preview.s.value : 12.6
                    lo: preview.s ? preview.s.lo : 10
                    hi: preview.s ? preview.s.hi : 15
                    valueText: preview.s ? preview.s.text : "12.6"
                    unit: preview.s ? preview.s.unit : "V"
                    bands: preview.s ? preview.s.bands
                         : [{ "c": "red", "lo": 10, "hi": 11.8 }, { "c": "yellow", "lo": 11.8, "hi": 12.2 }, { "c": "green", "lo": 12.2, "hi": 14.6 }] }
    }
    Component {
        id: percentPic
        NumberTile { radius: 10; palette: preview.palette; shape: preview.shape || "bar"
                     name: preview.s ? preview.s.name : "Fuel"
                     fraction: preview.s ? preview.s.fraction : 0.72
                     limitSide: preview.s ? preview.s.side : ""
                     limitLevel: preview.s ? preview.s.level : 0
                     shown: preview.s ? { "text": preview.s.text, "unit": preview.s.unit } : { "text": "72", "unit": "%" } }
    }
    Component {
        id: barsPic
        BarsTile {
            radius: 10; palette: preview.palette; name: preview.s ? preview.s.name : "Tanks"; shape: preview.shape || "vertical"
            bars: preview.s ? preview.s.bars : [{ "label": "Fuel", "fraction": 0.72, "text": "72%", "side": "", "level": 25, "stale": false },
                   { "label": "Water", "fraction": 0.45, "text": "45%", "side": "", "level": 25, "stale": false },
                   { "label": "Holding", "fraction": 0.3, "text": "30%", "side": "", "level": 25, "stale": false },
                   { "label": "House", "fraction": 0.86, "text": "86%", "side": "", "level": 25, "stale": false }]
        }
    }
    Component {
        id: windPic
        WindTile { radius: 10; palette: preview.palette; name: "Apparent wind"; angle: 38; speedText: "14.2 kn"; shape: preview.shape || "dial" }
    }
    Component {
        id: compassPic
        CompassTile { radius: 10; palette: preview.palette; name: "Wind"; heading: 42; apparentAngle: 35; apparentSpeed: "14.2 kn"
                      trueAngle: 48; trueSpeed: "10.8 kn"; course: 47; routeBearing: 30; routeNumber: 3 }
    }
    Component {
        id: directionPic
        DirectionTile { radius: 10; palette: preview.palette; name: "Heading"; direction: 214; shape: preview.shape || "card" }
    }
    Component {
        id: positionPic
        PositionTile { radius: 10; palette: preview.palette; name: "Position"
                       latText: L.positionText(47.684250, true, preview.shape || "dm"); lonText: L.positionText(-122.410933, false, preview.shape || "dm") }
    }
    Component {
        id: tidePic
        TideTile {
            radius: 10; palette: preview.palette; name: "Tide"; heightText: "2.4 m"; hasTrend: true; rising: true
            nextText: "High " + preview.hm(15, 20) + " · 3.1 m"; stationText: "Shilshole Bay"
            shape: preview.shape || "number"
            // A sample day of tide for the curve: [unix, metres] every half hour, from now on, and
            // its highs and lows.
            readonly property real t0: 1795300000
            at: t0
            curve: Array.from({ length: 49 }, (_, i) => [t0 + i * 1800, 1.8 + 1.3 * Math.sin(i * 1800 / 44712 * 2 * Math.PI + 0.4)])
            turns: [{ "unix": t0 + 9800, "height_m": 3.1, "high": true, "label": "H " + preview.hm(15, 20), "height": "3.1 m" },
                    { "unix": t0 + 32200, "height_m": 0.5, "high": false, "label": "L " + preview.hm(21, 33), "height": "0.5 m" },
                    { "unix": t0 + 54600, "height_m": 3.1, "high": true, "label": "H " + preview.hm(3, 46), "height": "3.1 m" }]
        }
    }
    Component {
        id: enginePic
        EngineTile {
            radius: 10; palette: preview.palette; name: "Main engine"
            rows: [["revolutions", 1850 / 60, "RPM", "1850 rpm"], ["temperature", 273.15 + 82, "Temperature", "82 °C"],
                   ["oilPressure", 3.4e5, "Oil pressure", "49 psi"]].map(r => {
                const x = E.row(r[0], r[1], 3600, true)
                return { "label": r[2], "text": r[3], "fraction": x.fraction, "zones": x.zones, "danger": x.danger }
            })
        }
    }
    Component {
        id: batteryPic
        BatteryTile { radius: 10; palette: preview.palette; name: "House battery"; voltText: "12.8 V"; charge: 0.86
                      chargeText: "86%"; currentText: "+12.0 A · charging"; tempText: "24 °C"; shape: preview.shape || "ring" }
    }
    Component {
        id: anchorPic
        AnchorTile {
            radius: 10; palette: preview.palette; name: "Anchor alarm"
            hasPosition: true
            lat: 47.68 + 18 / 111195; lon: -122.41 + 6 / 75000
            // No compass: the boat points at the anchor, as it lies to it.
            heading: NaN
            app: preview.window
            boatIcon: preview.window ? preview.window.fileUrl(preview.window.boatIcon) : ""
            anchor: ({ "lat": 47.68, "lon": -122.41, "radius_m": 30, "distance_m": 19, "bearing_deg": 200, "alarm": null,
                       "silenced": false,
                       "trail": [[47.68 + 4 / 111195, -122.41 - 9 / 75000], [47.68 + 12 / 111195, -122.41 - 12 / 75000],
                                 [47.68 + 19 / 111195, -122.41 - 2 / 75000], [47.68 + 18 / 111195, -122.41 + 6 / 75000]] })
        }
    }
    Component {
        id: clockPic
        ClockTile { radius: 10; palette: preview.palette; name: "Time"; clock12: preview.window ? preview.window.clock12 : false
                    at: new Date(2026, 10, 16, 14, 30).getTime() }
    }
    Component {
        id: sunPic
        SunTile { radius: 10; palette: preview.palette; name: "Sun"; riseText: preview.hm(7, 16); setText: preview.hm(16, 31)
                  nextText: "Sunset in 2 h 1 min"; daylightText: "Daylight 9 h 15 min" }
    }
    // A made-up winter's day for the two sun pictures: up from 07:16 to 16:31, 25° at noon.
    readonly property var winterDay: {
        const out = []
        for (let h = 0; h <= 24; h += 0.5)
            out.push({ "t": h * 3600, "alt": -42 + 67 * Math.cos((h - 11.9) / 24 * 2 * Math.PI) })
        return out
    }
    Component {
        id: sunPathPic
        SunPathTile { radius: 10; palette: preview.palette; name: "Sun path"; samples: preview.winterDay; now: 14.5 * 3600
                      riseText: preview.hm(7, 16); setText: preview.hm(16, 31); nowText: "Sun 14° up" }
    }
    Component {
        id: dayNightPic
        DayNightTile { radius: 10; palette: preview.palette; name: "Day and night"; stretches: L.lightStretches(preview.winterDay)
                       dayStart: 0; dayEnd: 86400; now: 14.5 * 3600; nextText: "Sunset in 2 h 1 min"
                       hourTexts: preview.window && preview.window.clock12 ? ["12 AM", "6 AM", "noon", "6 PM", "12 AM"] : ["00", "06", "12", "18", "24"]
                       riseText: preview.hm(7, 16); setText: preview.hm(16, 31) }
    }
    Component {
        id: moonPic
        MoonTile { radius: 10; palette: preview.palette; name: "Moon"; has: true; age: 0.3; illumination: 0.7
                   phaseText: "Waxing gibbous"; riseText: preview.hm(13, 2); setText: preview.hm(23, 59); nextText: "Full moon Tue 24" }
    }
    // A chart: water, a shore, a buoy and the boat.
    Component {
        id: chartPic
        Rectangle {
            id: chartPicture
            // In the chart's colors, as the chart tile is: dark mode leaves the chart in its day ones.
            readonly property string chartPalette: preview.palette === "dark" ? "day" : preview.palette
            function m(day, kept) { return Theme.at(day, chartPalette, kept) }
            radius: 10
            color: m("#eaf3fb", false)
            border.color: Theme.at("#d5dbe0", preview.palette, false)
            clip: true
            Canvas {
                anchors.fill: parent
                readonly property var inks: [chartPicture.m("#e7dcae", false), chartPicture.m("#b9d4ec", false),
                                             chartPicture.m("#b03c95", true), chartPicture.m("#16a34a", true),
                                             chartPicture.m("#e0201b", true)]
                onInksChanged: requestPaint()
                onPaint: {
                    const g = getContext("2d")
                    g.reset()
                    g.fillStyle = inks[0]
                    g.beginPath()
                    g.moveTo(0, 0); g.lineTo(90, 0); g.bezierCurveTo(70, 50, 120, 70, 95, 160); g.lineTo(0, 160); g.closePath()
                    g.fill()
                    g.fillStyle = inks[1]
                    g.beginPath()
                    g.moveTo(90, 0); g.bezierCurveTo(70, 50, 120, 70, 95, 160); g.lineTo(130, 160)
                    g.bezierCurveTo(150, 80, 105, 50, 125, 0); g.closePath()
                    g.fill()
                    g.strokeStyle = inks[2]; g.setLineDash([5, 4]); g.lineWidth = 1.5
                    g.beginPath(); g.moveTo(190, 0); g.lineTo(170, 160); g.stroke()
                    g.setLineDash([])
                    g.fillStyle = inks[3]; g.beginPath(); g.arc(205, 50, 5, 0, 2 * Math.PI); g.fill()
                    g.fillStyle = inks[4]
                    g.beginPath(); g.moveTo(160, 82); g.lineTo(150, 108); g.lineTo(160, 101); g.lineTo(170, 108); g.closePath(); g.fill()
                }
            }
        }
    }
    // A timeline: the time on the left, the strip of hours, the line.
    Component {
        id: timelinePic
        Rectangle {
            radius: 10
            color: Theme.at("#ffffff", preview.palette, false)
            border.color: Theme.at("#d5dbe0", preview.palette, false)
            Rectangle {
                x: 8; y: 8; width: 70; height: 64; radius: 8
                color: Theme.at("#1e2a33", preview.palette, false)
                Text { anchors.centerIn: parent; text: preview.hm(14, 30); font.pixelSize: 16; font.bold: true; color: Theme.at("#ffffff", preview.palette, false) }
            }
            Rectangle {
                x: 86; y: 8; width: 206; height: 64; radius: 4
                color: Theme.at("#eef1f3", preview.palette, false)
                Repeater {
                    model: 5
                    Rectangle { required property int index; x: 20 + index * 44; y: 52; width: 1; height: 12; color: Theme.at("#8c96a0", preview.palette, false) }
                }
                Rectangle { x: 30; width: 3; height: parent.height; color: Theme.at("#1b1f24", preview.palette, false) }
                Rectangle { x: 110; y: 22; width: 18; height: 18; radius: 9; color: Theme.at("#1d4ed8", preview.palette, true) }
            }
        }
    }
    Component {
        id: etaPic
        EtaTile { radius: 10; palette: preview.palette; name: "Arrival"; has: true; timeText: preview.hm(16, 52); lineText: "in 1 h 12 · 6.3 nm" }
    }
    Component {
        id: followPic
        FollowTile { radius: 10; palette: preview.palette; hasRoute: true
                     followColor: preview.window ? preview.window.routeColour : Theme.keep("#2563eb") }
    }
    Component {
        id: mobPic
        MobTile { radius: 10; palette: preview.palette }
    }
    Component {
        id: timerPic
        TimerTile { radius: 10; palette: preview.palette; name: "Timer"; timer: ({ "length_s": 300, "left_s": 222, "running": false }) }
    }
    Component {
        id: tideTimesPic
        TideTimesTile {
            radius: 10; palette: preview.palette; name: "Tide times"; has: true
            stationText: "Shilshole Bay · 1.2 nm"
            turns: [{ "high": true, "dayText": "Tue", "timeText": preview.hm(17, 36), "heightText": "11.2 ft" },
                    { "high": false, "dayText": "Wed", "timeText": preview.hm(0, 7), "heightText": "4.1 ft" },
                    { "high": true, "dayText": "Wed", "timeText": preview.hm(7, 13), "heightText": "10.4 ft" },
                    { "high": false, "dayText": "Wed", "timeText": preview.hm(13, 15), "heightText": "1.9 ft" }]
        }
    }
    Component {
        id: currentPic
        CurrentTile {
            radius: 10; palette: preview.palette; name: "Current"; has: true
            towardDeg: 205; speedText: "1.4 kn"; towardText: "toward 205° T"
            nextText: "Slack at " + preview.hm(15, 40); placeText: "Admiralty Inlet"
        }
    }
    Component {
        id: tideDepthPic
        NumberTile { radius: 10; palette: preview.palette; name: "Depth with tide"; shown: ({ "text": "18.4", "unit": "ft" }) }
    }
    // A picture: a little drawn seascape (sky, sun, sea, a sail).
    Component {
        id: imagePic
        Rectangle {
            id: seascape
            // A stand-in for a photo: dimmed at dusk and night, not turned dark.
            function k(day) { return Theme.at(day, preview.palette, true) }
            radius: 10
            color: k("#9fd3ef")
            clip: true
            Rectangle { x: 136; y: 22; width: 30; height: 30; radius: 15; color: seascape.k("#ffd75e") }
            Rectangle { y: 104; width: parent.width; height: parent.height - 104; color: seascape.k("#2e6fa3") }
            Canvas {
                anchors.fill: parent
                readonly property var inks: [seascape.k("#ffffff"), seascape.k("#3d4650")]
                onInksChanged: requestPaint()
                onPaint: {
                    const c = getContext("2d")
                    c.fillStyle = inks[0]
                    c.beginPath(); c.moveTo(70, 34); c.lineTo(70, 96); c.lineTo(106, 96); c.closePath(); c.fill()
                    c.beginPath(); c.moveTo(66, 44); c.lineTo(66, 96); c.lineTo(44, 96); c.closePath(); c.fill()
                    c.fillStyle = inks[1]
                    c.beginPath(); c.moveTo(40, 100); c.lineTo(112, 100); c.lineTo(102, 110); c.lineTo(50, 110); c.closePath(); c.fill()
                }
            }
        }
    }
    Component {
        id: textPic
        TextTile { radius: 10; palette: preview.palette; message: "Fuel dock closes at 6"; align: preview.shape === "left" ? "left" : "center" }
    }
    Component {
        id: plotterPic
        PlotterTile { radius: 10; palette: preview.palette; name: "This plotter"; cpu: 0.34; memory: 0.58; storage: 0.27
                      tempText: "61 °C"; power: "OK" }
    }
}
