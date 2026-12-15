// Tests for thinning the current arrows on the chart (qml/CurrentArrows.js). Run:
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import "../qml/CurrentArrows.js" as C

TestCase {
    name: "CurrentArrows"

    function arrow(name, lon, lat, kn, trend) {
        return { "type": "Feature", "geometry": { "type": "Point", "coordinates": [lon, lat] },
                 "properties": { "name": name, "kn": kn, "trend": trend || "flood" } }
    }
    function names(json) {
        return JSON.parse(json).features.map(f => f.properties.name).sort()
    }
    function thinned(features, zoom) {
        return names(C.thin(JSON.stringify({ "type": "FeatureCollection", "features": features }), zoom, 34))
    }

    function test_arrows_far_apart_all_stay() {
        compare(thinned([arrow("a", -122.4, 47.6, 1), arrow("b", -122.0, 47.6, 2)], 10), ["a", "b"])
    }

    function test_the_strongest_of_arrows_close_together_stays() {
        // 0.001° apart is under a pixel at zoom 10.
        compare(thinned([arrow("weak", -122.4, 47.6, 0.5), arrow("strong", -122.401, 47.6, 2.5)], 10), ["strong"])
    }

    function test_slack_goes_before_a_weak_current() {
        compare(thinned([arrow("slack", -122.4, 47.6, 0, "slack"), arrow("weak", -122.4005, 47.6, 0.1)], 10), ["weak"])
    }

    function test_zoomed_in_they_come_apart() {
        // About 0.003° (220 m) apart: within 34 px at zoom 12, far apart at zoom 17.
        const two = [arrow("a", -122.4, 47.6, 1), arrow("b", -122.397, 47.6, 2)]
        compare(thinned(two, 12), ["b"])
        compare(thinned(two, 17), ["a", "b"])
    }

    function test_arrows_either_side_of_a_cell_edge_are_still_compared() {
        // 34 px cells at zoom 14: two arrows either side of a cell edge, closer than 34 px.
        const w = 512 * Math.pow(2, 14), edge = 34 * Math.ceil((0.5 + -122.4 / 360) * w / 34)
        const lonAt = x => x / w * 360 - 180
        compare(thinned([arrow("a", lonAt(edge - 5), 47.6, 1), arrow("b", lonAt(edge + 5), 47.6, 2)], 14), ["b"])
    }

    function test_text_that_isnt_arrows_comes_back_as_it_was() {
        compare(C.thin("", 10, 34), "")
        compare(C.thin("not json", 10, 34), "not json")
        compare(C.thin("{}", 10, 34), "{}")
        compare(names(C.thin(JSON.stringify({ "features": [{ "properties": { "name": "x" } }] }), 10, 34)), [])
    }
}
