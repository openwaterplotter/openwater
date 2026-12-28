// The dashboard's tiles, one Component for each kind: it sets up that kind's tile item (NumberTile,
// WindTile...) from the page: the boat's values, the dashboard's style and the tile's own setup.
// DashboardPage's Loader takes `component(type, shape)` and gives the item it makes `tile`, the
// tile's place on the board (TileBox) with its setup.
import QtQuick
import "EngineArt.js" as E
import "DashLayout.js" as L
import QtQuick.Effects

QtObject {
    required property var page

    // The Component for a tile of `type` (its kind, as dash.rs names them) shown as `shape`.
    function component(type, shape) {
        return type === "chart" ? chartTile
             : type === "number" && (shape === "half" || shape === "dial") ? gaugeTile
             : type === "number" && shape === "graph" ? graphTile
             : type === "number" || type === "percent" ? numberTile
             : type === "wind" && shape === "compass" ? compassTile
             : type === "wind" ? windTile
             : type === "direction" ? directionTile
             : type === "bars" ? barsTile
             : type === "position" ? positionTile
             : type === "tide" ? tideTile
             : type === "engine" ? engineTile
             : type === "battery" ? batteryTile
             : type === "anchor" ? anchorTile
             : type === "timeline" ? timelineTile
             : type === "clock" ? clockTile
             : type === "sun" ? sunTile
             : type === "moon" ? moonTile
             : type === "sunpath" ? sunPathTile
             : type === "daylight" ? dayNightTile
             : type === "welcome" ? welcomeTile
             : type === "plotter" ? plotterTile
             : type === "text" ? textTile
             : type === "image" ? imageTile
             : type === "tidetimes" ? tideTimesTile
             : type === "current" ? currentTile
             : type === "tidedepth" ? tideDepthTile
             : type === "timer" ? timerTile
             : type === "eta" ? etaTile
             : type === "follow" ? followTile
             : type === "mob" ? mobTile : unknownTile
    }

    readonly property Component numberTile: Component {
        NumberTile {
            property var tile
            readonly property string tilePath: tile ? tile.path : ""
            path: tilePath
            value: L.averaged(page.boatValues.find(v => v.path === tilePath), tile ? tile.taverage : 0)
            readonly property string fullName: value ? value.name : tile && tile.tname ? tile.tname : page.nameOf(tilePath)
            readonly property string shortName: value && value.short ? value.short : tile && tile.tshort ? tile.tshort
                                              : page.usualShort(tilePath)
            // A label set up for the tile wins; else the short or full name.
            name: tile && tile.tlabel ? tile.tlabel : page.shortLabels && shortName !== "" ? shortName : fullName
            // A percentage: its level, and the limit it was set up with.
            readonly property var limit: tile && tile.twarn ? JSON.parse(tile.twarn) : null
            fraction: tile && tile.type === "percent" && value && typeof value.value === "number"
                      ? Math.max(0, Math.min(1, value.value)) : -1
            limitSide: limit && limit.side ? limit.side : ""
            limitLevel: limit && typeof limit.level === "number" ? limit.level : 0
            shape: tile && tile.tshape ? tile.tshape : "bar"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            shown: page.valueText(value)
            rangeTexts: tile && tile.tminmax ? page.rangeLine(value, tile.tminmax) : []
            markRoom: tile ? tile.markRoom : 0
            labelSize: page.labelFor(height)
            // A tap shows the controls (locked).
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // A number as a line over time: the samples the core keeps (graphs.rs).
    readonly property Component graphTile: Component {
        GraphTile {
            property var tile
            readonly property string tilePath: tile ? tile.path : ""
            readonly property var v: page.boatValues.find(x => x.path === tilePath)
            // Its kind and name from what the boat sends, whatever time the timeline shows (the
            // page's values are none at another time).
            readonly property var live: page.core.boatValues.find(x => x.path === tilePath)
            readonly property string kind: live ? live.kind : tile && tile.tkind ? tile.tkind : "number"
            every: tile ? tile.tevery : 10
            shownPoints: tile ? tile.tpoints : 0
            // The timeline moved: the line slides with it.
            shiftS: page.window ? page.window.timeOffset : 0
            numberAt: tile ? tile.tnumber : "above"
            // In SI; the tile turns what it draws into the user's units (`scale`).
            points: { page.core.graphTick; return page.core.graphPoints(tilePath, every) }
            scale: page.unitConv(kind)
            name: tile && tile.tlabel ? tile.tlabel : live ? (page.shortLabels && live.short ? live.short : live.name)
                  : tile && tile.tname ? tile.tname : page.nameOf(tilePath)
            // Back in time: the value then, from the line; ahead: none.
            readonly property var then: {
                if (shiftS >= 0) return null
                const r = points
                const i = r.length - 1 + Math.round(shiftS / every)
                return i >= 0 && i < r.length && isFinite(r[i]) ? { "kind": kind, "path": tilePath, "value": r[i] } : null
            }
            shown: page.valueText(shiftS < 0 ? then : v)
            stale: !!v && v.stale && shiftS === 0
            markRoom: tile ? tile.markRoom : 0
            labelSize: page.labelFor(height)
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // A number as a needle on a scale: the scale and bands set up with it,
    // shown in the user's units.
    readonly property Component gaugeTile: Component {
        GaugeTile {
            property var tile
            readonly property string tilePath: tile ? tile.path : ""
            readonly property var v: L.averaged(page.boatValues.find(x => x.path === tilePath), tile ? tile.taverage : 0)
            readonly property string kind: v ? v.kind : "number"
            readonly property var gscale: tile ? JSON.parse(tile.tscale) : null
            readonly property var start: page.gaugeStart(tilePath, kind, NaN)
            readonly property var shownNow: page.valueText(v)
            readonly property string fullName: v ? v.name : tile && tile.tname ? tile.tname : page.nameOf(tilePath)
            readonly property string shortName: v && v.short ? v.short : tile && tile.tshort ? tile.tshort
                                              : page.usualShort(tilePath)
            name: tile && tile.tlabel ? tile.tlabel : page.shortLabels && shortName !== "" ? shortName : fullName
            shape: tile ? tile.tshape : "half"
            lo: page.shownOf(kind, gscale ? gscale.lo : start.lo)
            hi: page.shownOf(kind, gscale ? gscale.hi : start.hi)
            bands: (tile ? JSON.parse(tile.tbands) : []).map(b => ({ "c": b.c, "lo": page.shownOf(kind, b.lo), "hi": page.shownOf(kind, b.hi) }))
            value: v && typeof v.value === "number" ? page.shownOf(kind, v.value) : NaN
            valueText: shownNow.text
            unit: shownNow.unit
            low: tile && (tile.tminmax === "low" || tile.tminmax === "both") && v && typeof v.low === "number" ? page.shownOf(kind, v.low) : NaN
            high: tile && (tile.tminmax === "high" || tile.tminmax === "both") && v && typeof v.high === "number" ? page.shownOf(kind, v.high) : NaN
            rangeTexts: tile && tile.tminmax ? page.rangeLine(v, tile.tminmax) : []
            labelSize: page.labelFor(height)
            stale: !!v && v.stale
            markRoom: tile ? tile.markRoom : 0
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component windTile: Component {
        WindTile {
            property var tile
            markRoom: tile ? tile.markRoom : 0
            // Apparent wind, or true (the other is the marker and the small line), or both at once.
            readonly property bool useTrue: !!tile && tile.tsource === "true"
            readonly property bool useBoth: !!tile && tile.tsource === "both"
            function avg(v) { return L.averaged(v, tile ? tile.taverage : 0) }
            function val(path) { return avg(page.boatValues.find(v => v.path === path)) }
            function deg(v) { return v && typeof v.value === "number" ? v.value * 180 / Math.PI : NaN }
            function speed(v) {
                const s = page.valueText(v)
                return s.text === "--" ? "--" : s.text + " " + s.unit
            }
            readonly property var trueWind: L.trueWind(page.boatValues)
            readonly property var trueAngleValue: avg(trueWind.angle)
            readonly property var trueSpeedValue: avg(trueWind.speed)
            readonly property var mainAngle: useTrue ? trueAngleValue : val("environment.wind.angleApparent")
            readonly property var mainSpeed: useTrue ? trueSpeedValue : val("environment.wind.speedApparent")
            readonly property var otherAngleValue: useTrue ? val("environment.wind.angleApparent") : trueAngleValue
            readonly property var otherSpeed: useTrue ? val("environment.wind.speedApparent") : trueSpeedValue
            note: !trueWind.ground ? "" : useBoth ? "true wind over ground" : useTrue ? "over ground" : ""
            both: useBoth
            angle: deg(mainAngle)
            speedText: speed(mainSpeed)
            trueAngle: deg(trueAngleValue)
            trueSpeedText: speed(trueSpeedValue)
            otherAngle: useBoth ? NaN : deg(otherAngleValue)
            otherText: useBoth ? "" : otherSpeed || !isNaN(otherAngle)
                       ? (useTrue ? "apparent " : "true ") + speed(otherSpeed)
                         + (isNaN(otherAngle) ? "" : " · " + Math.round(Math.abs(otherAngle)) + "°") : ""
            stale: (!!mainAngle && mainAngle.stale) || (!!mainSpeed && mainSpeed.stale)
                   || (useBoth && ((!!trueAngleValue && trueAngleValue.stale) || (!!trueSpeedValue && trueSpeedValue.stale)))
            shape: tile && tile.tshape ? tile.tshape : "dial"
            name: tile && tile.tlabel ? tile.tlabel : useBoth ? "Wind"
                  : page.shortLabels ? (useTrue ? "TWA" : "AWA") : (useTrue ? "True wind" : "Apparent wind")
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            // A tap shows the controls (locked).
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // The wind on a compass (a look of the wind tile): both winds, the heading,
    // the course over ground and the route point headed for.
    readonly property Component compassTile: Component {
        CompassTile {
            property var tile
            function val(path) { return page.boatValues.find(v => v.path === path) }
            // The winds alone are averaged: the card turns with the boat.
            function wind(path) { return L.averaged(val(path), tile ? tile.taverage : 0) }
            function deg(v) { return v && typeof v.value === "number" ? v.value * 180 / Math.PI : NaN }
            function speed(v) {
                const s = page.valueText(v)
                return s.text === "--" ? "--" : s.text + " " + s.unit
            }
            readonly property var headingValue: val("navigation.headingTrue")
            readonly property var courseValue: val("navigation.courseOverGroundTrue")
            readonly property var apparentAngleValue: wind("environment.wind.angleApparent")
            readonly property var trueWind: L.trueWind(page.boatValues)
            readonly property var trueAngleValue: L.averaged(trueWind.angle, tile ? tile.taverage : 0)
            readonly property var apparentSpeedValue: wind("environment.wind.speedApparent")
            readonly property var trueSpeedValue: L.averaged(trueWind.speed, tile ? tile.taverage : 0)
            overGround: trueWind.ground
            markRoom: tile ? tile.markRoom : 0
            // Following a route: the point headed for (none at another time on the timeline).
            readonly property var route: page.window && !page.notNow ? page.window.route : ({})
            readonly property var toNext: route && route.following && route.to_next ? route.to_next : null
            heading: !isNaN(deg(headingValue)) ? deg(headingValue) : deg(courseValue)
            headingIsCourse: isNaN(deg(headingValue)) && !isNaN(deg(courseValue))
            course: deg(courseValue)
            apparentAngle: deg(apparentAngleValue)
            apparentSpeed: speed(apparentSpeedValue)
            trueAngle: deg(trueAngleValue)
            trueSpeed: speed(trueSpeedValue)
            routeBearing: toNext ? toNext.bearing_deg : NaN
            routeNumber: toNext && typeof route.next === "number" ? route.next + 1 : 0
            // Every value drawn: the heading, or the course in its place, the course, both winds.
            stale: [headingValue, courseValue, apparentAngleValue, apparentSpeedValue, trueAngleValue, trueSpeedValue].some(v => !!v && v.stale)
            name: tile && tile.tlabel ? tile.tlabel : "Wind"
            labelSize: page.labelFor(height)
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component directionTile: Component {
        DirectionTile {
            property var tile
            markRoom: tile ? tile.markRoom : 0
            readonly property string tilePath: tile ? tile.path : ""
            readonly property var value: L.averaged(page.boatValues.find(v => v.path === tilePath), tile ? tile.taverage : 0)
            readonly property var second: tile && tile.talso
                                          ? L.averaged(page.boatValues.find(v => v.path === tile.talso), tile.taverage) : undefined
            function deg(v) { return v && typeof v.value === "number" ? v.value * 180 / Math.PI : NaN }
            readonly property string fullName: value ? value.name : tile && tile.tname ? tile.tname : page.nameOf(tilePath)
            readonly property string shortName: value && value.short ? value.short : tile && tile.tshort ? tile.tshort
                                              : page.usualShort(tilePath)
            direction: deg(value)
            magnetic: tilePath.endsWith("Magnetic")
            also: deg(second)
            alsoMagnetic: !!tile && tile.talso.endsWith("Magnetic")
            // The second's short name; magnetic is shown by the "M" after the number.
            alsoLabel: !tile || !tile.talso ? ""
                       : second ? (second.short || second.name).replace(/ M$/, "")
                       : (page.usualShort(tile.talso) || page.nameOf(tile.talso)).replace(/ M$/, "")
            stale: (!!value && value.stale) || (!!second && second.stale)
            shape: tile && tile.tshape ? tile.tshape : "rose"
            name: tile && tile.tlabel ? tile.tlabel : page.shortLabels && shortName !== "" ? shortName : fullName
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            // A tap shows the controls (locked).
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component barsTile: Component {
        BarsTile {
            property var tile
            readonly property var paths: {
                try { return tile ? JSON.parse(tile.tpaths) : [] } catch (e) { return [] }
            }
            readonly property var labels: {
                try { return tile ? JSON.parse(tile.tlabels) : {} } catch (e) { return {} }
            }
            // Each bar: its value, and the limit remembered for that value (shared with its
            // Percentage tile).
            bars: page.barsOf(paths, labels, p => page.remembered[p] || {}, page.boatValues)
            shape: tile && tile.tshape ? tile.tshape : "vertical"
            name: tile && tile.tlabel ? tile.tlabel : "Levels"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            // A tap shows the controls (locked).
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component positionTile: Component {
        PositionTile {
            property var tile
            readonly property string fmt: tile && tile.tshape ? tile.tshape : "dm"
            readonly property bool has: page.core.hasPosition && !page.notNow
            latText: has ? L.positionText(page.core.latitude, true, fmt) : "--"
            lonText: has ? L.positionText(page.core.longitude, false, fmt) : "--"
            stale: page.core.positionStale
            name: tile && tile.tlabel ? tile.tlabel : page.shortLabels ? "POS" : "Position"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // The anchor alarm (FR-NAV-011): the core's anchor watch (`alarm.anchor`),
    // dropped and raised from here while locked; its distance is set up in edit mode.
    readonly property Component anchorTile: Component {
        AnchorTile {
            property var tile
            anchor: (page.core.alarm || {}).anchor || null
            radiusM: page.core.settings["anchor.radius"] ?? 30
            // At another time on the timeline: no position, as if the GPS had stopped (the
            // alarm itself keeps to the real time, docs/10 §10.7).
            hasPosition: page.core.hasPosition && !page.notNow
            stale: page.core.positionStale
            lat: page.core.latitude
            lon: page.core.longitude
            heading: page.core.orientationSource === "heading" ? page.core.orientationDeg : NaN
            course: page.core.orientationSource !== "" ? page.core.orientationDeg : NaN
            courseUncertain: page.core.orientationSource === "" || page.core.orientationUncertain
            app: page.window
            boatIcon: page.window.fileUrl(page.window.boatIcon)
            boatIconStale: page.window.fileUrl(page.window.boatIconStale)
            name: tile && tile.tlabel ? tile.tlabel : "Anchor alarm"
            palette: page.tilePalette
            labelAlign: page.labelAlign
            editing: page.editing
            radius: page.tileRadius
            border.width: page.tileBorder
            onDropHere: page.core.anchorDropHere()
            onTypePosition: page.openAnchorTyping()
            onRaise: page.raiseAsked = true
            onAdjust: page.openAnchorAdjust()
            showChart: tile ? tile.tchart : false
            window: page.window
            viewName: tile ? "anchor_" + page.dash.id + "_" + tile.tid : "anchor_none"
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component clockTile: Component {
        ClockTile {
            id: clockBox
            property var tile
            // The minute turns over on time: checked each second.
            property real now: Date.now()
            Timer { interval: 1000; running: true; repeat: true; onTriggered: clockBox.now = Date.now() }
            at: now + page.window.timeOffset * 1000
            timeShift: page.window.timeOffset
            shiftText: page.window.offsetText(page.window.timeOffset)
            clock12: page.window.clock12
            // Its time zone (the tile's shape): "" this device's, "boat" where
            // the boat is (the core's sky.zone, from the GPS), "utc", or a zone chosen.
            readonly property string zone: tile ? tile.tshape : ""
            readonly property bool boatUnknown: zone === "boat" && !page.hasSky
            function offsetOf(z) {
                const r = page.core.zoneOffset(z, at)
                return r.valid ? r.offset_s : NaN
            }
            zoneOffset: zone === "" || boatUnknown ? NaN : zone === "utc" ? 0
                      : offsetOf(zone === "boat" ? page.sky.zone : zone)
            zoneName: zone === "boat" ? (boatUnknown ? "No GPS: this device's" : "Boat")
                    : zone === "" || zone === "utc" ? "" : page.zoneCity(zone)
            name: tile && tile.tlabel ? tile.tlabel : "Time"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component sunTile: Component {
        SunTile {
            property var tile
            // Its times in the boat's zone unless set otherwise.
            readonly property string zone: tile ? tile.tzone : "boat"
            readonly property real rise: page.skyTimeIn("sunrise", zone)
            readonly property real set: page.skyTimeIn("sunset", zone)
            // First and last light: civil or nautical twilight, if set up (shape).
            readonly property string twilight: tile ? tile.tshape : ""
            riseText: page.timeIn(zone, rise)
            setText: page.timeIn(zone, set)
            dawnText: twilight === "civil" || twilight === "nautical" ? page.timeIn(zone, page.skyTimeIn(twilight + "_dawn", zone)) : ""
            duskText: twilight === "civil" || twilight === "nautical" ? page.timeIn(zone, page.skyTimeIn(twilight + "_dusk", zone)) : ""
            zoneText: page.hasSky ? page.zoneLine(zone, page.sky.at) : ""
            daylightText: !isNaN(rise) && !isNaN(set) && set > rise ? "Daylight " + L.hoursText(set - rise) : ""
            readonly property var next: page.hasSky ? L.nextSunEvent(page.sky.events, page.sky.at) : null
            nextText: next ? (next.kind === "sunrise" ? "Sunrise" : "Sunset") + " in " + L.hoursText(next.unix - page.sky.at) : ""
            note: !page.hasSky ? "Waiting for the boat's position"
                : isNaN(rise) && isNaN(set) ? (page.sky.sun_altitude_deg > 0 ? "The sun is up all day" : "The sun stays below the horizon all day")
                : ""
            name: tile && tile.tlabel ? tile.tlabel : "Sun"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component sunPathTile: Component {
        SunPathTile {
            property var tile
            readonly property string zone: tile ? tile.tzone : "boat"
            readonly property var today: page.sunDay(zone)
            samples: today.samples
            now: page.hasSky ? page.sky.at : NaN
            riseText: page.timeIn(zone, page.skyTimeIn("sunrise", zone))
            setText: page.timeIn(zone, page.skyTimeIn("sunset", zone))
            readonly property var high: L.highestOf(samples)
            highText: high && high.alt > 0 ? "Highest " + Math.round(high.alt) + "° at " + page.timeIn(zone, high.t) : ""
            nowText: !page.hasSky ? "" : page.sky.sun_altitude_deg > 0 ? "Sun " + Math.round(page.sky.sun_altitude_deg) + "° up"
                   : "Sun below the horizon"
            zoneText: page.hasSky ? page.zoneLine(zone, page.sky.at) : ""
            note: !page.hasSky ? "Waiting for the boat's position" : samples.length < 2 ? "Calculating the sun's path…" : ""
            name: tile && tile.tlabel ? tile.tlabel : "Sun path"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component dayNightTile: Component {
        DayNightTile {
            property var tile
            readonly property string zone: tile ? tile.tzone : "boat"
            readonly property var today: page.sunDay(zone)
            stretches: L.lightStretches(today.samples)
            dayStart: today.day[0]
            dayEnd: today.day[1]
            now: page.hasSky ? page.sky.at : NaN
            // Short, so five fit: "06", "12" (24-hour), or "6 AM", "noon" (12-hour).
            hourTexts: page.window && page.window.clock12 ? ["12 AM", "6 AM", "noon", "6 PM", "12 AM"] : ["00", "06", "12", "18", "24"]
            readonly property var next: page.hasSky ? L.nextSunEvent(page.sky.events, page.sky.at) : null
            nextText: next ? (next.kind === "sunrise" ? "Sunrise" : "Sunset") + " in " + L.hoursText(next.unix - page.sky.at) : ""
            riseText: page.timeIn(zone, page.skyTimeIn("sunrise", zone))
            setText: page.timeIn(zone, page.skyTimeIn("sunset", zone))
            zoneText: page.hasSky ? page.zoneLine(zone, page.sky.at) : ""
            note: !page.hasSky ? "Waiting for the boat's position" : stretches.length === 0 ? "Calculating the day…" : ""
            name: tile && tile.tlabel ? tile.tlabel : "Day and night"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component moonTile: Component {
        MoonTile {
            property var tile
            readonly property var m: page.hasSky ? page.sky.moon : null
            has: !!m
            age: m ? m.age : 0
            illumination: m ? m.illumination : 0
            south: page.hasSky && page.sky.lat < 0
            phaseText: m ? L.moonName(m.age) : ""
            // Its times in the boat's zone unless set otherwise.
            readonly property string zone: tile ? tile.tzone : "boat"
            riseText: page.timeIn(zone, page.skyTimeIn("moonrise", zone))
            setText: page.timeIn(zone, page.skyTimeIn("moonset", zone))
            zoneText: page.hasSky ? page.zoneLine(zone, page.sky.at) : ""
            // The sooner of the next full and new moon: "Full moon Thu 26".
            nextText: {
                if (!m) return ""
                const full = m.next_full ?? Infinity, nw = m.next_new ?? Infinity
                if (!isFinite(full) && !isFinite(nw)) return ""
                const t = Math.min(full, nw)
                return (full <= nw ? "Full moon " : "New moon ") + page.dayNameIn(zone, t)
            }
            note: "Waiting for the boat's position"
            name: tile && tile.tlabel ? tile.tlabel : "Moon"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // The timeline: the Chart page's time slider as a tile. Moving it moves the
    // one Clock: tides, charts (depths, currents, wind) and the ghost boat follow; what the boat
    // sends now grays (notNow). Its buttons are on its strip.
    readonly property Component timelineTile: Component {
        Rectangle {
            id: timelineBox
            property var tile
            color: "transparent"
            TimeBar {
                id: tileBar
                anchors.fill: parent
                app: page.window
                core: page.core
                closable: false
                // While editing it takes no touch: the tile is moved, not the time.
                enabled: !page.editing
                onEnabledChanged: if (!enabled) playing = false
                // The dashboard's colors, light or dark, as its other tiles.
                palette: page.tilePalette
                radius: page.tileRadius
                border.width: page.tileBorder
                border.color: Theme.at("#d5dbe0", page.tilePalette, false)
            }
            // Its drags are the timeline's (not a swipe to another dashboard):
            // while a finger is on it, the page's swipe is off, as on a chart.
            PointHandler {
                acceptedDevices: PointerDevice.AllDevices
                onActiveChanged: page.chartTouched = active
            }
        }
    }

    readonly property Component tideTile: Component {
        TideTile {
            id: tideBox
            property var tile
            // The core answers for a view; each tide tile is one (not a chart's name: closing it
            // would close the chart's answers).
            readonly property string viewName: tile ? "tidetile_" + page.dash.id + "_" + tile.tid : ""
            readonly property var answer: viewName !== "" && page.core.viewAnswers[viewName]
                                          ? page.core.viewAnswers[viewName].chartTide : undefined
            readonly property var w: page.window
            readonly property bool has: page.core.hasPosition
            property bool asked: false
            // The curve's span: 6 hours back to 12 ahead; a wide tile from now, about 3 hours a
            // centimetre of curve (wider shows the tide further on), 6 to 72.
            readonly property real hoursBack: wide ? 0 : 6
            readonly property real hoursAhead: wide ? Math.max(6, Math.min(72, Math.round(curveWidth / page.pxPerMm / 10 * 3))) : 12
            function ask() {
                if (!has || viewName === "") return
                page.core.tideChart(viewName, page.core.latitude, page.core.longitude, "", true, hoursBack, hoursAhead)
                asked = true
                askedLat = page.core.latitude
                askedLon = page.core.longitude
            }
            // Asked again at once when the boat has moved half a kilometre since (a nearer station,
            // or a move across the water, needn't wait the minute).
            property real askedLat: NaN
            property real askedLon: NaN
            readonly property bool movedOn: page.movedFrom(askedLat, askedLon)
            // Later, not here: ask() moves askedLat, which movedOn reads.
            onMovedOnChanged: if (movedOn) Qt.callLater(ask)
            onHasChanged: ask()
            // A tile being resized asks once it settles.
            onHoursAheadChanged: spanTimer.restart()
            onHoursBackChanged: spanTimer.restart()
            Timer { id: spanTimer; interval: 300; onTriggered: tideBox.ask() }
            dayName: (unix) => Qt.formatDateTime(new Date(unix * 1000), "ddd")
            // The tide moves slowly: a minute is often enough, and the boat a minute on is near.
            Timer { interval: 60000; running: true; repeat: true; triggeredOnStart: true; onTriggered: tideBox.ask() }
            // The timeline moved: asked again at once, four times a second at most.
            Connections { target: page.window; function onTimeOffsetChanged() { if (!timeSlide.running) timeSlide.start() } }
            Timer { id: timeSlide; interval: 250; onTriggered: tideBox.ask() }
            Component.onDestruction: if (viewName !== "") page.core.viewClose(viewName)
            note: !has ? "Waiting for the boat's position" : !answer ? (asked ? "No tide station near the boat" : "") : ""
            heightText: answer ? w.tideHeightText(answer.height_m) : ""
            hasTrend: !!answer && answer.rising !== undefined
            rising: !!answer && !!answer.rising
            nextText: answer && answer.next
                      ? (answer.next.high ? "High " : "Low ") + w.timeOfDay(answer.next.unix) + " · " + w.tideHeightText(answer.next.height_m) : ""
            stationText: answer ? answer.station + " · " + page.distanceText(answer.distance_m) : ""
            curve: answer && answer.curve ? answer.curve : []
            turns: answer && answer.turns ? answer.turns.map(t => Object.assign({ "label": (t.high ? "H " : "L ") + w.timeOfDay(t.unix),
                                                                                  "height": w.tideHeightText(t.height_m) }, t)) : []
            at: answer ? answer.at : 0
            shape: tile && tile.tshape ? tile.tshape : "number"
            name: tile && tile.tlabel ? tile.tlabel : "Tide"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component engineTile: Component {
        EngineTile {
            property var tile
            readonly property string eid: tile && tile.tsource ? tile.tsource : "main"
            readonly property var parts: {
                try { return tile ? JSON.parse(tile.tpaths) : [] } catch (e) { return [] }
            }
            function val(p) { return page.boatValues.find(v => v.path === "propulsion." + eid + "." + p) }
            // (Not "state": every item has one already, for its states.)
            readonly property var engineState: val("state")
            readonly property var rpm: val("revolutions")
            readonly property bool running: engineState ? engineState.value === "started"
                                                  : !!rpm && typeof rpm.value === "number" && rpm.value >= 5
            rows: parts.map(pid => {
                const v = val(pid)
                const x = v && typeof v.value === "number" ? v.value : NaN
                const r = E.row(pid, x, tile ? tile.tredline : 0, running)
                const s = page.valueText(v)
                const p = E.part(pid)
                return { "label": p ? p.label : pid, "text": s.text + (s.text !== "--" && s.unit ? " " + s.unit : ""),
                         "fraction": r.fraction, "zones": r.zones, "danger": r.danger }
            })
            stopped: !running && (!!engineState || !!rpm)
            stale: parts.some(p => { const v = val(p); return !!v && v.stale })
            name: tile && tile.tlabel ? tile.tlabel : page.unitName("engine", eid)
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component batteryTile: Component {
        BatteryTile {
            property var tile
            readonly property string bid: tile && tile.tsource ? tile.tsource : "house"
            readonly property string base: "electrical.batteries." + bid
            function val(p) { return page.boatValues.find(v => v.path === base + "." + p) }
            readonly property var volt: val("voltage")
            readonly property var soc: val("capacity.stateOfCharge")
            readonly property var amps: val("current")
            readonly property var temp: val("temperature")
            readonly property var remaining: val("capacity.timeRemaining")
            function shown(v) { const s = page.valueText(v); return s.text === "--" ? "" : s.text + (s.unit ? " " + s.unit : "") }
            // The charge's limit: the one remembered for it (its Percentage tile's), else the likely one.
            readonly property var limit: page.limitFor(base + ".capacity.stateOfCharge")
            voltText: volt ? (shown(volt) || "--") : "--"
            charge: soc && typeof soc.value === "number" ? Math.max(0, Math.min(1, soc.value)) : -1
            chargeText: charge >= 0 ? Math.round(charge * 100) + "%" : ""
            low: charge >= 0 && limit.side !== ""
                 && (limit.side === "below" ? charge * 100 < limit.level : charge * 100 > limit.level)
            currentText: {
                if (!amps || typeof amps.value !== "number") return ""
                const a = amps.value
                const figure = (a >= 0.05 ? "+" : a <= -0.05 ? "−" : "") + Math.abs(a).toFixed(1) + " A"
                if (a > 0.1) return figure + " · charging"
                const t = remaining && typeof remaining.value === "number" ? E.timeLeft(remaining.value) : ""
                return t ? figure + " · " + t : figure
            }
            tempText: temp ? "Temperature " + shown(temp) : ""
            stale: [volt, soc, amps].some(v => !!v && v.stale)
            shape: tile && tile.tshape ? tile.tshape : "ring"
            name: tile && tile.tlabel ? tile.tlabel : page.unitName("battery", bid)
            labelSize: page.labelFor(height)
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component chartTile: Component {
        Rectangle {
            id: chartBox
            property var tile
            // The dashboard it's on, as it was made: going to another dashboard changes page.dash
            // before this tile goes, and its view would be kept under the other's name (the chart
            // would come back at its starting zoom).
            property string dashId: ""
            clip: true
            color: Theme.c("#ffffff")
            // Over a picture background the corners can't be painted in the
            // background's color (chartFrame, below): cut instead. A layer, so only then: it's
            // redrawn with every frame of the map, as ImageTile's.
            readonly property bool cutCorners: page.backgroundPicture && page.tileRadius > 0
            layer.enabled: cutCorners
            layer.effect: MultiEffect {
                maskEnabled: true
                maskSource: chartMask
                maskThresholdMin: 0.5
                maskSpreadAtMin: 1.0
            }
            Rectangle {
                id: chartMask
                anchors.fill: parent
                radius: page.tileRadius
                color: Theme.keep("#000000")
                visible: false
                layer.enabled: chartBox.cutCorners
            }
            ChartView {
                id: tileChart
                // Above its timeline while that's open (it pushes the map up, as the Chart page's).
                anchors { left: parent.left; right: parent.right; top: parent.top
                          bottom: chartTimeBar.visible ? chartTimeBar.top : parent.bottom }
                window: page.window
                core: page.window.core
                chartStyles: page.window.chartStyles
                // The core keeps this chart's answers by this name (docs/10 §10.12).
                viewName: chartBox.tile && chartBox.dashId !== "" ? "dash_" + chartBox.dashId + "_" + chartBox.tile.tid : "dash_none"
                shown: page.shown && !!chartBox.tile
                layers: chartBox.tile ? page.chartLayersOf(chartBox.tile.tid, chartBox.tile.layers, chartBox.tile.twind) : ({})
                showRoute: chartBox.tile ? chartBox.tile.troute : true
                showRouteBar: chartBox.tile ? chartBox.tile.troutebar : true
                showSpeed: chartBox.tile ? chartBox.tile.tspeed : true
                showLayersButton: chartBox.tile ? chartBox.tile.tlayersbutton : true
                showTimelineButton: chartBox.tile ? chartBox.tile.ttimeline : true
                showZoomButtons: chartBox.tile ? chartBox.tile.tzoom : true
                showFollowButtons: chartBox.tile ? chartBox.tile.tfollow : true
                showInfoCard: chartBox.tile ? chartBox.tile.tinfocard : true
                showWindButton: chartBox.tile ? chartBox.tile.twindbutton : true
                showMobButton: chartBox.tile ? chartBox.tile.tmob : true
                roomHeight: chartBox.height
            }
            // Its timeline, opened by its clock button or the tap card's tide
            // or current: along the bottom, on the one Clock with any timeline tile, in the
            // dashboard's colors. Its ✕ closes it.
            TimeBar {
                id: chartTimeBar
                visible: tileChart.timelineOpen && tileChart.timelineAvailable && !page.editing
                anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                height: visible ? tileChart.timelineHeight : 0
                app: page.window
                core: page.core
                palette: page.tilePalette
            }
            readonly property var chart: tileChart
            // A touch on it makes it the chart in use (the tap panel, route bar and cards follow
            // it). A PointHandler only watches: the map under it still gets the touch.
            Item {
                anchors.fill: parent
                z: 100
                PointHandler {
                    onActiveChanged: if (active && chartBox.tile) page.activeChartTid = chartBox.tile.tid
                }
            }
            Component.onCompleted: {
                dashId = page.dash ? page.dash.id : ""
                page.chartBoxes = page.chartBoxes.concat([chartBox])
            }
            Component.onDestruction: page.chartBoxes = page.chartBoxes.filter(b => b !== chartBox)
            // Its rounded corners and border, painted over the map: clipping a map to a rounded
            // shape costs a layer redrawn with every frame; this is still unless the tile changes.
            Canvas {
                id: chartFrame
                anchors.fill: parent
                readonly property var look: [page.tileRadius, page.tileBorder, String(page.backgroundColor), chartBox.cutCorners,
                                             String(Theme.at("#d5dbe0", page.tilePalette, false)), width, height]
                onLookChanged: requestPaint()
                onPaint: {
                    const c = getContext("2d")
                    c.reset()
                    const r = Math.min(page.tileRadius, width / 2, height / 2)
                    const rounded = (inset, radius) => {
                        const w = width - 2 * inset, h = height - 2 * inset
                        c.moveTo(inset + radius, inset)
                        c.arcTo(inset + w, inset, inset + w, inset + h, radius)
                        c.arcTo(inset + w, inset + h, inset, inset + h, radius)
                        c.arcTo(inset, inset + h, inset, inset, radius)
                        c.arcTo(inset, inset, inset + w, inset, radius)
                        c.closePath()
                    }
                    if (r > 0 && !chartBox.cutCorners) {
                        c.fillStyle = String(page.backgroundColor)
                        c.beginPath()
                        c.rect(0, 0, width, height)
                        rounded(0, r)
                        // Only outside the rounded shape (Qt's canvas takes the rule this way).
                        c.fillRule = Qt.OddEvenFill
                        c.fill()
                    }
                    if (page.tileBorder > 0) {
                        c.strokeStyle = String(Theme.at("#d5dbe0", page.tilePalette, false))
                        c.lineWidth = page.tileBorder
                        c.beginPath()
                        rounded(page.tileBorder / 2, Math.max(0, r - page.tileBorder / 2))
                        c.stroke()
                    }
                }
            }
            // Every touch on the chart is the chart's: a tap outside it
            // shows the dashboard's controls, so a chart never fills the whole grid. While a
            // finger is on it, the page's swipe is off.
            PointHandler {
                acceptedDevices: PointerDevice.AllDevices
                onActiveChanged: page.chartTouched = active
            }
        }
    }

    // ---- The countdown timer and the ETA ----
    readonly property Component timerTile: Component {
        TimerTile {
            property var tile
            timer: page.core.timer || ({})
            // The core keeps the timer in memory: after a restart, the tile's length again (while
            // it's at rest; a timer counting down isn't touched).
            // (When its tile is set, just after it's made: `tile` isn't there yet when completed.)
            onTileChanged: {
                const t = page.core.timer || {}
                // Its saved length, from the dashboard's tiles by its id.
                const saved = tile ? page.tiles.find(x => x.id === tile.tid) : null
                const s = saved && saved.seconds > 0 ? saved.seconds : 0
                if (s > 0 && !t.running && !t.done && (t.left_s ?? 0) === (t.length_s ?? 0) && s !== t.length_s)
                    page.core.timerSet(s)
            }
            onStartPause: running ? page.core.timerPause() : page.core.timerStart()
            onReset: page.core.timerReset()
            onSilence: page.core.alarmsSilence()
            name: tile && tile.tlabel ? tile.tlabel : "Timer"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component etaTile: Component {
        EtaTile {
            property var tile
            readonly property var w: page.window
            readonly property var r: page.core.route || ({})
            readonly property bool toEnd: !tile || tile.tshape !== "next"
            readonly property bool hasRoute: (r.waypoints || []).length >= 2
            readonly property real etaS: toEnd ? (r.final_eta_s ?? NaN) : (r.next_eta_s ?? NaN)
            readonly property real distM: toEnd ? (r.remaining_m ?? NaN) : (r.to_next ? r.to_next.distance_m : NaN)
            // Ticks so the time of day stays right between states.
            property real nowS: Date.now() / 1000
            Timer { interval: 10000; running: true; repeat: true; onTriggered: parent.nowS = Date.now() / 1000 }
            readonly property bool planning: !r.following && toEnd && typeof r.plan_s === "number"
            has: hasRoute && ((!!r.following && !isNaN(etaS)) || planning)
            note: !hasRoute ? "No route on the chart"
                  : !r.following ? (toEnd ? "No cruising speed set" : "Follow the route to see when you'll be there")
                  : "Waiting for the boat to move"
            timeText: planning ? w.durationText(r.plan_s) : has ? w.timeOfDay(nowS + etaS) : "--"
            lineText: planning ? "whole route, cruising speed"
                      : has ? "in " + w.durationText(etaS) + (isNaN(distM) ? "" : " · " + page.distanceText(distM)) : ""
            name: tile && tile.tlabel ? tile.tlabel
                  : toEnd ? "Arrival" : "Next route point" + (r.following && typeof r.next === "number" ? " (" + (r.next + 1) + ")" : "")
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // Follow / Stop for the route: a tile of its own, placed where it suits.
    readonly property Component followTile: Component {
        FollowTile {
            property var tile
            readonly property var r: page.core.route || ({})
            hasRoute: (r.waypoints || []).length >= 2
            following: !!r.following
            followColor: page.window.routeColour
            active: !page.editing
            palette: page.tilePalette
            radius: page.tileRadius
            border.width: page.tileBorder
            onFollowOrStop: page.core.routeFollow(!r.following)
        }
    }

    readonly property Component mobTile: Component {
        MobTile {
            property var tile
            elapsed: page.window.mob ? page.window.mobElapsed(page.window.mob.elapsed_s) : ""
            active: !page.editing
            palette: page.tilePalette
            radius: page.tileRadius
            border.width: page.tileBorder
            onPressed: page.window.pressMob()
        }
    }

    // ---- Tide times, the current, and the depth with the tide ----
    readonly property Component tideTimesTile: Component {
        TideTimesTile {
            id: ttBox
            property var tile
            readonly property string viewName: tile ? "tidetimes_" + page.dash.id + "_" + tile.tid : ""
            readonly property var answer: viewName !== "" && page.core.viewAnswers[viewName]
                                          ? page.core.viewAnswers[viewName].chartTide : undefined
            readonly property var w: page.window
            readonly property bool hasPos: page.core.hasPosition
            property bool asked: false
            // The highs and lows of the next two days, from the Clock's time.
            function ask() {
                if (!hasPos || viewName === "") return
                page.core.tideChart(viewName, page.core.latitude, page.core.longitude, "", true, 0, 48)
                asked = true
                askedLat = page.core.latitude
                askedLon = page.core.longitude
            }
            // Asked again at once when the boat has moved half a kilometre since (a nearer station,
            // or a move across the water, needn't wait the minute).
            property real askedLat: NaN
            property real askedLon: NaN
            readonly property bool movedOn: page.movedFrom(askedLat, askedLon)
            // Later, not here: ask() moves askedLat, which movedOn reads.
            onMovedOnChanged: if (movedOn) Qt.callLater(ask)
            onHasPosChanged: ask()
            Timer { interval: 60000; running: true; repeat: true; triggeredOnStart: true; onTriggered: ttBox.ask() }
            Connections { target: page.window; function onTimeOffsetChanged() { if (!ttSlide.running) ttSlide.start() } }
            Timer { id: ttSlide; interval: 250; onTriggered: ttBox.ask() }
            Component.onDestruction: if (viewName !== "") page.core.viewClose(viewName)
            has: !!answer && !!answer.turns && answer.turns.some(t => t.unix >= answer.at)
            note: !hasPos ? "Waiting for the boat's position" : !answer ? (asked ? "No tide station near the boat" : "") : "No highs or lows ahead"
            turns: !answer || !answer.turns ? [] : answer.turns.filter(t => t.unix >= answer.at).map(t => ({
                "high": !!t.high, "dayText": Qt.formatDateTime(new Date(t.unix * 1000), "ddd"),
                "timeText": w.timeOfDay(t.unix), "heightText": w.tideHeightText(t.height_m) }))
            stationText: answer ? answer.station + " · " + page.distanceText(answer.distance_m) : ""
            name: tile && tile.tlabel ? tile.tlabel : "Tide times"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component currentTile: Component {
        CurrentTile {
            id: curBox
            property var tile
            readonly property string viewName: tile ? "current_" + page.dash.id + "_" + tile.tid : ""
            readonly property var answer: viewName !== "" && page.core.viewAnswers[viewName]
                                          ? page.core.viewAnswers[viewName].current : undefined
            readonly property var w: page.window
            readonly property bool hasPos: page.core.hasPosition
            property bool asked: false
            // The place within 10 nm of the boat; its day around the Clock's time.
            function ask() {
                if (!hasPos || viewName === "") return
                const t = Date.now() / 1000 + page.window.timeOffset
                page.core.currentView(viewName, page.core.latitude, page.core.longitude, 18520, t - 3600, t + 26 * 3600)
                asked = true
                askedLat = page.core.latitude
                askedLon = page.core.longitude
            }
            // Asked again at once when the boat has moved half a kilometre since (a nearer station,
            // or a move across the water, needn't wait the minute).
            property real askedLat: NaN
            property real askedLon: NaN
            readonly property bool movedOn: page.movedFrom(askedLat, askedLon)
            // Later, not here: ask() moves askedLat, which movedOn reads.
            onMovedOnChanged: if (movedOn) Qt.callLater(ask)
            onHasPosChanged: ask()
            Timer { interval: 60000; running: true; repeat: true; triggeredOnStart: true; onTriggered: curBox.ask() }
            Connections { target: page.window; function onTimeOffsetChanged() { if (!curSlide.running) curSlide.start() } }
            Timer { id: curSlide; interval: 250; onTriggered: curBox.ask() }
            Component.onDestruction: if (viewName !== "") page.core.viewClose(viewName)
            readonly property real kn: answer && typeof answer.kn === "number" ? answer.kn : NaN
            readonly property bool slack: !isNaN(kn) && Math.abs(kn) < (answer.slack_kn || 0.2)
            has: !!answer && !isNaN(kn)
            note: !hasPos ? "Waiting for the boat's position" : asked ? "No current station near the boat" : ""
            towardDeg: slack || isNaN(kn) ? NaN : (kn >= 0 ? answer.flood_deg : answer.ebb_deg)
            speedText: isNaN(kn) ? "--" : slack ? "Slack" : w.speedText(Math.abs(kn))
            towardText: isNaN(towardDeg) ? "" : "toward " + w.bearingText(towardDeg)
            nextText: !answer || !answer.next ? ""
                      : answer.next.kind === "slack" ? "Slack at " + w.timeOfDay(answer.next.unix)
                      : "Strongest " + w.speedText(Math.abs(answer.next.kn)) + " at " + w.timeOfDay(answer.next.unix)
            placeText: answer ? answer.name + (answer.estimated ? " · estimated" : "") : ""
            name: tile && tile.tlabel ? tile.tlabel : "Current"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    // The depth with the tide: the depth sounder's, as measured, until the
    // timeline moves; then that depth changed by how much the tide will have risen or fallen
    // since now (the nearest station's prediction), so the depth then.
    readonly property Component tideDepthTile: Component {
        NumberTile {
            id: tdBox
            property var tile
            readonly property string viewName: tile ? "tidedepth_" + page.dash.id + "_" + tile.tid : ""
            readonly property var answer: viewName !== "" && page.core.viewAnswers[viewName]
                                          ? page.core.viewAnswers[viewName].chartTide : undefined
            readonly property bool hasPos: page.core.hasPosition
            function ask() {
                if (!hasPos || viewName === "") return
                page.core.tideChart(viewName, page.core.latitude, page.core.longitude, "", false)
                askedLat = page.core.latitude
                askedLon = page.core.longitude
            }
            // Asked again at once when the boat has moved half a kilometre since (a nearer station,
            // or a move across the water, needn't wait the minute).
            property real askedLat: NaN
            property real askedLon: NaN
            readonly property bool movedOn: page.movedFrom(askedLat, askedLon)
            // Later, not here: ask() moves askedLat, which movedOn reads.
            onMovedOnChanged: if (movedOn) Qt.callLater(ask)
            onHasPosChanged: ask()
            Timer { interval: 60000; running: true; repeat: true; triggeredOnStart: true; onTriggered: tdBox.ask() }
            Connections { target: page.window; function onTimeOffsetChanged() { if (!tdSlide.running) tdSlide.start() } }
            Timer { id: tdSlide; interval: 250; onTriggered: tdBox.ask() }
            Component.onDestruction: if (viewName !== "") page.core.viewClose(viewName)
            // The sounder's depth now (the real now, whatever the timeline shows): below the
            // transducer, else the keel, else the surface.
            readonly property var measured: ["environment.depth.belowTransducer", "environment.depth.belowKeel",
                                             "environment.depth.belowSurface"]
                .map(p => page.core.boatValues.find(v => v.path === p)).find(v => !!v && typeof v.value === "number") || null
            // The tide and the depth when the timeline was last at now.
            property real tideNow: NaN
            property real depthNow: NaN
            onAnswerChanged: if (answer && !page.notNow) tideNow = answer.height_m
            onMeasuredChanged: if (measured && !page.notNow) depthNow = measured.value
            readonly property real adjusted: page.notNow && answer && !isNaN(tideNow) && !isNaN(depthNow)
                                             ? depthNow + answer.height_m - tideNow : NaN
            path: measured ? measured.path : "environment.depth.belowTransducer"
            value: page.notNow ? (isNaN(adjusted) ? null : { "kind": "depth", "value": adjusted, "stale": false })
                               : measured
            shown: page.valueText(value)
            name: page.notNow && answer ? "Depth at " + page.window.timeOfDay(answer.at)
                  : tile && tile.tlabel ? tile.tlabel : page.shortLabels ? "DEPTH" : "Depth with tide"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            valueAlign: page.valueAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component imageTile: Component {
        ImageTile {
            property var tile
            readonly property var frame: tile ? page.frameOf(JSON.parse(tile.tframe)) : page.frameOf(null)
            source: tile ? page.pictureUrl(tile.tpicture) : ""
            zoom: frame[0]
            px: frame[1]
            py: frame[2]
            caption: tile ? tile.tlabel : ""
            palette: page.tilePalette
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component textTile: Component {
        TextTile {
            property var tile
            message: tile ? tile.ttext : ""
            name: tile ? tile.tlabel : ""
            align: tile && (tile.tshape === "left" || tile.tshape === "right") ? tile.tshape : "center"
            textSize: tile ? tile.tsize : 0
            boxed: !tile || tile.tbox
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: boxed ? page.tileBorder : 0
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component plotterTile: Component {
        PlotterTile {
            property var tile
            function val(p) { return page.boatValues.find(v => v.path === "environment.plotter." + p) }
            function ratio(v) { return v && typeof v.value === "number" ? Math.max(0, Math.min(1, v.value)) : -1 }
            readonly property var cpuV: val("cpu.utilisation")
            readonly property var memV: val("memory.utilisation")
            readonly property var diskV: val("disk.utilisation")
            readonly property var tempV: val("cpu.temperature")
            readonly property var powerV: val("power")
            cpu: ratio(cpuV)
            memory: ratio(memV)
            storage: ratio(diskV)
            tempText: {
                if (!tempV) return ""
                const s = page.valueText(tempV)
                return s.text === "--" ? "" : s.text + (s.unit ? " " + s.unit : "")
            }
            heat: {
                const c = tempV && typeof tempV.value === "number" ? tempV.value - 273.15 : 0
                return c >= 80 ? 2 : c >= 70 ? 1 : 0
            }
            power: powerV && typeof powerV.value === "string" ? powerV.value : ""
            stale: [cpuV, memV].some(v => !!v && v.stale)
            name: tile && tile.tlabel ? tile.tlabel : "This plotter"
            palette: page.tilePalette
            layout: page.tileLayout
            labelAlign: page.labelAlign
            radius: page.tileRadius
            border.width: page.tileBorder
            TapHandler { enabled: !page.editing; onTapped: page.poke() }
        }
    }

    readonly property Component welcomeTile: Component {
        WelcomeTile {
            property var tile
            editing: page.editing
            palette: page.tilePalette
            layout: page.tileLayout
            onEditTapped: page.showLock()
        }
    }

    readonly property Component unknownTile: Component {
        Rectangle {
            property var tile
            radius: page.tileRadius
            color: Theme.c("#ffffff")
            Text {
                anchors.centerIn: parent
                width: parent.width - 16
                wrapMode: Text.WordWrap
                horizontalAlignment: Text.AlignHCenter
                text: "Needs a newer version of the app"
                font.pixelSize: 14
                color: Theme.c("#5b6670")
            }
        }
    }
}
