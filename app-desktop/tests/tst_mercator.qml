// Tests for Web Mercator as the map draws it (qml/Mercator.js). Run:
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import "../qml/Mercator.js" as M

TestCase {
    name: "Mercator"

    function test_the_world_is_512_pixels_wide_at_zoom_0_and_doubles_each_level() {
        compare(M.worldSize(0), 512)
        compare(M.worldSize(3), 4096)
    }

    function test_the_middle_of_the_world_is_0_0() {
        compare(M.mercX(0), 0.5)
        fuzzyCompare(M.mercY(0), 0.5, 1e-12)
        compare(M.mercX(-180), 0)
        compare(M.mercX(180), 1)
    }

    function test_north_is_up() {
        verify(M.mercY(47.6) < 0.5)
        verify(M.mercY(-33.9) > 0.5)
        // The square map's top edge: about 85.05° N.
        fuzzyCompare(M.mercY(85.0511287798), 0, 1e-9)
    }

    function test_the_short_way_round_across_the_date_line() {
        fuzzyCompare(M.lonNear(-179.99, 179.99), 180.01, 1e-9)
        fuzzyCompare(M.lonNear(179.99, -179.99), -180.01, 1e-9)
        fuzzyCompare(M.lonNear(180.01, 0), -179.99, 1e-9)
        fuzzyCompare(M.lonNear(-122.4, -122.3), -122.4, 1e-9)
    }

    function test_there_and_back() {
        for (const [lat, lon] of [[47.6062, -122.3321], [-33.8568, 151.2153], [0, 0], [64.1466, -21.9426]]) {
            fuzzyCompare(M.latOf(M.mercY(lat)), lat, 1e-9)
            fuzzyCompare(M.lonOf(M.mercX(lon)), lon, 1e-9)
        }
    }
}
