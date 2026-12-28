// Tests for the dashboard's grid and the tiles' helpers (qml/DashLayout.js and the tiles' .js files;
// the dashboards' rules are the core's, tested there: chartcore dash.rs). Run:
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import "../qml/DashLayout.js" as L
import "../qml/WindArt.js" as W
import "../qml/DirArt.js" as D
import "../qml/EngineArt.js" as E

TestCase {
    name: "DashLayout"

    function test_grid_is_whole_cells_that_fill_the_page() {
        // The Pi's 7in screen: about 5.2 px a millimetre, the rail's 88 px aside.
        const g = L.grid(712, 480, 5.2)
        compare(g.cols, 13)
        compare(g.rows, 9)
        compare(g.cellW * g.cols, 712)
        compare(g.cellH * g.rows, 480)
        const tiny = L.grid(5, 5, 5)
        compare([tiny.cols, tiny.rows], [1, 1])
    }

    // Not scaled down: this screen's cells, as far as the tiles reach, and a
    // view of the screen's size moved over it.
    function test_a_dashboard_bigger_than_the_screen_is_moved_over() {
        const screen = { "cols": 30, "rows": 20, "cellW": 40, "cellH": 40 }
        // Laid out on a bigger screen, its tiles reaching 50 x 25: all there, in cells of this one.
        const g = L.fullGrid(screen, { "cols": 50, "rows": 25, "tiles": [{ "x": 45, "y": 20, "w": 5, "h": 5 }] })
        compare([g.cols, g.rows, g.cellW, g.cellH], [50, 25, 40, 40])
        // Its grid alone, with no tiles out there, doesn't make it bigger.
        compare(L.fullGrid(screen, { "cols": 50, "rows": 25, "tiles": [] }).cols, 30)
        compare(L.fullGrid(screen, null), screen)
        // The view stays on the grid.
        compare(L.clampOffset([12, 3], g, screen), [12, 3])
        compare(L.clampOffset([40, -2], g, screen), [20, 0])
        compare(L.clampOffset(null, g, screen), [0, 0])
        compare(L.clampOffset(["x", 1], g, screen), [0, 1])
    }

    function test_a_dashboard_smaller_than_the_screen_fills_it() {
        const screen = { "cols": 30, "rows": 20, "cellW": 40, "cellH": 40 }
        // Made on a 15 x 10 screen: each cell twice as big both ways.
        const small = { "tiles": [{ "x": 0, "y": 0, "w": 10, "h": 10 }, { "x": 10, "y": 4, "w": 5, "h": 6 }] }
        verify(L.stretches(screen, small))
        const g = L.stretchedGrid(screen, small)
        compare([g.cols, g.rows, g.cellW, g.cellH], [15, 10, 80, 80])
        // Short only across: stretched across; down, as fullGrid (past the edge).
        const g2 = L.stretchedGrid(screen, { "tiles": [{ "x": 0, "y": 0, "w": 20, "h": 25 }] })
        compare([g2.cols, g2.rows, g2.cellW, g2.cellH], [20, 25, 60, 40])
        // Reaching both edges, or no tiles: nothing to stretch.
        verify(!L.stretches(screen, { "tiles": [{ "x": 0, "y": 0, "w": 30, "h": 20 }] }))
        verify(!L.stretches(screen, { "tiles": [] }))
    }

    // As the core sends it (averages.rs), for the seconds the tiles ask for.
    function test_a_value_averaged_for_its_tile() {
        const v = { "path": "environment.wind.speedApparent", "kind": "speed", "value": 7.2, "stale": true,
                    "low": 1, "high": 9, "averages": { "5": 6.1, "30": 0 } }
        compare(L.averaged(v, 5).value, 6.1)
        compare(L.averaged(v, 30).value, 0)
        // The rest is the value's own.
        compare([L.averaged(v, 5).stale, L.averaged(v, 5).low, L.averaged(v, 5).high], [true, 1, 9])
        compare(v.value, 7.2)
        // Not averaged, or no average yet: the value itself.
        compare(L.averaged(v, 0), v)
        compare(L.averaged(v, 10), v)
        compare(L.averaged({ "value": 3 }, 5).value, 3)
        compare(L.averaged(undefined, 5), undefined)
    }

    // As the core sends them (wind.rs): the pair marked is the one to show.
    function wind(ground, origin) {
        const v = (path, kind, chosen, by) => ({ "path": "environment.wind." + path, "kind": kind, "value": 1,
                                                 "true_wind": chosen, "origin": by })
        return [v("angleApparent", "angle", false, "instruments"), v("speedApparent", "speed", false, "instruments"),
                v("angleTrueWater", "angle", !ground, origin), v("speedTrue", "speed", !ground, origin),
                v("angleTrueGround", "angle", ground, origin), v("speedOverGround", "speed", ground, origin)]
    }

    function test_the_true_wind_is_the_cores_choice() {
        const water = L.trueWind(wind(false, "instruments"))
        compare([water.angle.path, water.speed.path, water.ground],
                ["environment.wind.angleTrueWater", "environment.wind.speedTrue", false])
        const ground = L.trueWind(wind(true, "instruments"))
        compare([ground.angle.path, ground.speed.path, ground.ground],
                ["environment.wind.angleTrueGround", "environment.wind.speedOverGround", true])
        const none = L.trueWind([])
        compare([none.angle, none.speed, none.ground], [undefined, undefined, false])
    }

    function test_a_tile_is_marked_only_for_what_was_worked_out() {
        const mark = (values, type, shape, source, path, also) =>
            L.markOf(L.markedValues(type, shape, source, path || "", also || "", values))
        for (const by of ["openwater", "signalk"]) {
            const v = wind(false, by)
            compare(mark(v, "wind", "dial", "true"), by)
            compare(mark(v, "wind", "dial", "both"), by)
            compare(mark(v, "wind", "compass", "apparent"), by)
            // The other wind, small beside the tile's own, isn't what the mark is about.
            compare(mark(v, "wind", "dial", "apparent"), "")
            compare(mark(v, "number", "", "", "environment.wind.speedTrue"), by)
            compare(mark(v, "direction", "rose", "", "environment.wind.angleApparent", "environment.wind.angleTrueWater"), by)
            compare(mark(v, "number", "", "", "environment.wind.speedApparent"), "")
        }
        compare(mark(wind(false, "instruments"), "wind", "dial", "true"), "")
        compare(mark(wind(false, "device"), "wind", "dial", "true"), "")
        // Nothing to show, nothing to mark: not sent, or empty.
        compare(mark([], "number", "", "", "environment.wind.speedTrue"), "")
        compare(L.markOf([{ "value": null, "origin": "openwater" }]), "")
        compare(mark(wind(false, "openwater"), "clock", "", ""), "")
    }

    function test_wind_text_and_places() {
        compare(W.sideText(-51), "51° port")
        compare(W.sideText(48.4), "48° starboard")
        compare(W.sideText(0.2), "0°")
        compare(W.sideShort(-20), "20° P")
        compare(W.sideWord(30), "STARBOARD")
        compare(W.sideText(NaN), "--")
        // Straight right of the bow is 3 o'clock; astern is straight down.
        const east = W.pt(100, 100, 50, 90)
        verify(Math.abs(east.x - 150) < 1e-9 && Math.abs(east.y - 100) < 1e-9)
        const astern = W.pt(100, 100, 50, 180)
        verify(Math.abs(astern.x - 100) < 1e-9 && Math.abs(astern.y - 150) < 1e-9)
    }

    function test_direction_text() {
        compare(D.dirText(17), "017°")
        compare(D.dirText(359.6), "000°")
        compare(D.dirText(-10, true), "350°M")
        compare(D.dirText(NaN), "--")
        compare(D.cardinal(17), "NNE")
        compare(D.cardinal(350), "N")
        compare(D.cardinal(225), "SW")
        compare(D.turn(350, 10), 20)
        compare(D.turn(10, 350), -20)
        compare(D.turn(0, 180), 180)
    }

    function test_bar_limits_in_words() {
        compare(L.limitText({ "side": "below", "level": 25 }), "Below 25 %")
        compare(L.limitText({ "side": "above", "level": 80.4 }), "Above 80 %")
        compare(L.limitText({ "side": "", "level": 25 }), "No highlight")
        compare(L.limitText(undefined), "No highlight")
        compare(L.barLabel("Fresh water level"), "Fresh water")
        compare(L.barLabel("Fuel current level"), "Fuel")
        compare(L.barLabel("House state of charge"), "House")
        compare(L.barLabel("Engine load"), "Engine load")
    }

    function test_position_text() {
        compare(L.positionText(47.681867, true, "dm"), "47°40.912′ N")
        compare(L.positionText(-122.410017, false, "dm"), "122°24.601′ W")
        compare(L.positionText(47.681867, true, "dms"), "47°40′54.7″ N")
        compare(L.positionText(-5.5, false, "dms"), "005°30′00.0″ W")
        compare(L.positionText(47.681867, true, "dd"), "47.68187° N")
        compare(L.positionText(-33.9, true, "dd"), "33.90000° S")
        compare(L.positionText(59.99999999, true, "dm"), "60°00.000′ N")
        compare(L.positionText(NaN, true, "dm"), "--")
    }

    function test_parse_coord() {
        const near = (a, b) => Math.abs(a - b) < 1e-6
        verify(near(L.parseCoord("47 41.107 N", true), 47 + 41.107 / 60))
        verify(near(L.parseCoord("47°41.107′ N", true), 47 + 41.107 / 60))
        verify(near(L.parseCoord("N 47 41.107", true), 47 + 41.107 / 60))
        verify(near(L.parseCoord("47 41 06.4 n", true), 47 + 41 / 60 + 6.4 / 3600))
        verify(near(L.parseCoord("122°30.049'W", false), -(122 + 30.049 / 60)))
        verify(near(L.parseCoord("-122.5", false), -122.5))
        verify(near(L.parseCoord("47.6851", true), 47.6851))
        verify(near(L.parseCoord("47 41,107 N", true), 47 + 41.107 / 60))
        // What the position tile writes reads back.
        verify(near(L.parseCoord(L.positionText(-122.410017, false, "dm"), false), -122.410017))
        // Not one: empty, words, the wrong side, two sides, a minute of 60, out of range, a
        // fraction before the end.
        for (const bad of ["", "abc", "47 N 3", "47 41 E", "S 47 N", "-47 S", "47 60 N", "95", "47.5 30"])
            verify(isNaN(L.parseCoord(bad, true)), bad)
        verify(isNaN(L.parseCoord("181 W", false)))
        verify(isNaN(L.parseCoord("47 N", false)))
    }

    function test_short_labels_shown_only_when_abbreviations() {
        verify(L.isAbbreviation("SOG", "Speed over ground"))
        verify(L.isAbbreviation("DBT", "Depth"))
        verify(L.isAbbreviation("HDG M", "Heading (magnetic)"))
        verify(!L.isAbbreviation("FUEL", "Fuel level"))
        verify(!L.isAbbreviation("FRESH WATER", "Fresh water level"))
        verify(!L.isAbbreviation("HOUSE %", "House battery charge"))
        verify(!L.isAbbreviation("PROPANE", "Propane level"))
        verify(!L.isAbbreviation("", "Port engine load"))
    }

    function test_sun_and_moon_words() {
        const evs = [{ "kind": "sunset", "unix": 50 }, { "kind": "sunrise", "unix": 100 }, { "kind": "moonrise", "unix": 120 },
                     { "kind": "sunset", "unix": 200 }, { "kind": "sunrise", "unix": 300 }]
        compare(L.eventIn(evs, "sunrise", 90, 250), 100)
        compare(L.eventIn(evs, "sunset", 90, 250), 200)
        verify(isNaN(L.eventIn(evs, "moonset", 0, 400)))
        compare(L.nextSunEvent(evs, 110).unix, 200)
        compare(L.nextSunEvent(evs, 400), null)
        compare(L.moonName(0.01), "New moon")
        compare(L.moonName(0.99), "New moon")
        compare(L.moonName(0.1), "Waxing crescent")
        compare(L.moonName(0.25), "First quarter")
        compare(L.moonName(0.4), "Waxing gibbous")
        compare(L.moonName(0.5), "Full moon")
        compare(L.moonName(0.6), "Waning gibbous")
        compare(L.moonName(0.75), "Last quarter")
        compare(L.moonName(0.85), "Waning crescent")
        compare(L.hoursText(8 * 3600 + 25 * 60), "8 h 25 min")
        compare(L.hoursText(45 * 60), "45 min")
    }

    function test_anchor_picture() {
        // 30 m north and east, near 47° N.
        const o = L.anchorOffset(47.7, -122.4, 47.7 + 30 / 111195, -122.4 + 30 / (111195 * Math.cos(47.7 * Math.PI / 180)))
        verify(Math.abs(o[0] - 30) < 0.1 && Math.abs(o[1] - 30) < 0.1)
        compare(L.anchorSpan(30, 10), 34.5)
        compare(L.anchorSpan(30, 60), 66)
        // Bow east: a point east of the boat is straight up, one north is to the left.
        const near = (a, b) => Math.abs(a[0] - b[0]) < 1e-9 && Math.abs(a[1] - b[1]) < 1e-9
        verify(near(L.bowUp([10, 0], 90), [0, 10]))
        verify(near(L.bowUp([0, 10], 90), [-10, 0]))
        verify(near(L.bowUp([3, 4], 0), [3, 4]))
        // 10 m east, then back.
        const m = L.movedBy(47.7, -122.4, 90, 10)
        const back = L.anchorOffset(47.7, -122.4, m[0], m[1])
        verify(Math.abs(back[0] - 10) < 0.01 && Math.abs(back[1]) < 0.01)
        // On the 180° meridian: 20 m east of the anchor, on the other side of it.
        const east = L.movedBy(-17, 179.9999, 90, 20)
        verify(east[1] < -179.999)
        const across = L.anchorOffset(-17, 179.9999, east[0], east[1])
        verify(Math.abs(across[0] - 20) < 0.01 && Math.abs(across[1]) < 0.01)
    }

    function test_engine_rows_and_zones() {
        // 3800 rpm past a 3600 red line: danger; 1800: not.
        verify(E.row("revolutions", 3800 / 60, 3600, true).danger)
        verify(!E.row("revolutions", 1800 / 60, 3600, true).danger)
        compare(E.row("revolutions", 1800 / 60, 3600, true).fraction, 1800 / (3600 * 1.15))
        // Low oil pressure is danger only while running.
        verify(E.row("oilPressure", 0.5e5, 3600, true).danger)
        verify(!E.row("oilPressure", 0, 3600, false).danger)
        // Hot: 104 °C.
        verify(E.row("temperature", 273.15 + 104, 3600, true).danger)
        verify(!E.row("temperature", 273.15 + 82, 3600, true).danger)
        // Hours and gear are words, no bar.
        compare(E.row("runTime", 3600, 3600, true).fraction, -1)
        compare(E.row("temperature", NaN, 3600, true).fraction, -1)
        compare(E.row("temperature", NaN, 3600, true).zones.length, 2)
    }

    function test_engines_and_banks_found() {
        const paths = ["propulsion.port.revolutions", "propulsion.port.temperature", "propulsion.starboard.revolutions",
                       "electrical.batteries.house.voltage", "electrical.batteries.start.voltage", "navigation.position"]
        compare(E.idsUnder(paths, "propulsion."), ["port", "starboard"])
        compare(E.idsUnder(paths, "electrical.batteries."), ["house", "start"])
        compare(E.engineName("main"), "Engine")
        compare(E.engineName("generator"), "Generator")
        compare(E.bankName("start"), "Engine battery")
        compare(E.bankName("house"), "House battery")
        // Numbered, as NMEA 2000 gateways send them: counted from 1.
        compare(E.bankName("0"), "Battery 1")
        compare(E.bankName("1"), "Battery 2")
        compare(E.engineName("0"), "Engine")
        compare(E.engineName("1"), "Engine 2")
        compare(E.idsUnder(["electrical.batteries.0.voltage", "electrical.batteries.1.voltage", "electrical.batteries.0.current"],
                           "electrical.batteries."), ["0", "1"])
        compare(E.defaultRedline("generator"), 2000)
        compare(E.timeLeft(11 * 3600 + 100), "about 11 h left")
        compare(E.timeLeft(40 * 60), "about 40 min left")
        compare(E.timeLeft(-5), "")
    }

    function test_a_wind_drawing_keeps_clear_of_the_mark_in_its_corner() {
        const room = 24
        for (const art of [[W.SIZES, W.ENDS], [D.SIZES, D.ENDS], [{ "rose": D.SIZES.rose }, { "rose": D.ROSE_ALSO_ENDS }]]) {
            for (const look in art[0]) {
                const size = art[0][look], ends = art[1][look]
                // Tiles of every shape, from tall to wide.
                for (let w = 80; w <= 600; w += 20) for (let h = 60; h <= 400; h += 20) {
                    const f = W.fit(size, ends, w, h, room)
                    for (const e of ends)
                        verify(f.x + e[0] * f.k <= w - room + 0.01 || f.y + e[1] * f.k <= h - room + 0.01, `${look} ${w}x${h}`)
                    verify(f.x >= -0.01 && f.y >= -0.01 && f.x + size[0] * f.k <= w + 0.01 && f.y + size[1] * f.k <= h + 0.01)
                }
            }
        }
        // Clear of it already, or no mark: as large as fits, in the middle.
        compare(W.fit([100, 100], [[90, 90]], 300, 100, room), { "k": 1, "x": 100, "y": 0 })
        compare(W.fit([100, 100], [[90, 90]], 100, 100, 0), { "k": 1, "x": 0, "y": 0 })
        // In the way: above it where the tile is tall, beside it where it's wide.
        compare(W.fit([100, 100], [[90, 90]], 100, 110, room).k, 0.86)
        compare(W.fit([100, 100], [[90, 90]], 110, 100, room).x, 0)
    }

    // The sun path and day-and-night tiles.
    function test_sun_path_for_the_day_and_its_light() {
        // A made-up day: the sun every hour from midnight, up from 06:00 to 18:00, 60° at noon.
        const path = []
        for (let h = 0; h <= 30; h++) path.push(60 * Math.sin((h - 6) / 24 * 2 * Math.PI))
        const day = L.sunPathIn(path, 0, 3600, 0, 86400)
        compare(day[0].t, 0)
        compare(day[day.length - 1].t, 86400)
        fuzzyCompare(L.highestOf(day).alt, 60, 0.01)
        compare(L.highestOf(day).t, 12 * 3600)
        // Half an hour in, between two samples: in proportion.
        fuzzyCompare(L.sunPathIn(path, 0, 3600, 1800, 7200)[0].alt, (path[0] + path[1]) / 2, 0.01)
        // Not covered: nothing.
        compare(L.sunPathIn(path, 0, 3600, -3600, 86400).length, 0)
        compare(L.lightAt(10), "day")
        compare(L.lightAt(-3), "civil")
        compare(L.lightAt(-9), "nautical")
        compare(L.lightAt(-20), "night")
        // Night, nautical, civil, day, then back: seven stretches, the day's from 06:00 to 18:00
        // or so (sunrise counts the sun's top edge, a little before its middle is up).
        const light = L.lightStretches(day)
        compare(light.map(x => x.light), ["night", "nautical", "civil", "day", "civil", "nautical", "night"])
        const daylight = light[3]
        verify(Math.abs(daylight.from - 6 * 3600) < 600 && Math.abs(daylight.to - 18 * 3600) < 600)
        // Each stretch begins where the last ended.
        for (let i = 1; i < light.length; i++) compare(light[i].from, light[i - 1].to)
    }

}
