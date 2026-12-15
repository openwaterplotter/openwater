// Tests for what the chart's strip shows (qml/Strip.js). Run:
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import "../qml/Strip.js" as S

TestCase {
    name: "Strip"

    readonly property var fmt: ({
        nmText: m => (m / 1852).toFixed(2) + " nm",
        speedText: kn => kn.toFixed(1) + " kn",
        durationText: s => Math.round(s / 60) + " min",
        clockText: s => "4:15 PM"
    })
    readonly property var noFigures: ({ speed: null, course: null, depth: null, wind: null })

    function test_until_chosen_the_wide_chart_shows_the_ends_figures_too() {
        compare(S.ids("", false), ["speed", "next_distance", "next_time"])
        compare(S.ids("", true), ["speed", "next_distance", "next_time", "end_distance", "end_arrival"])
        compare(S.ids("depth,,speed", true), ["depth", "speed"])
    }

    function test_the_unit_is_split_off_a_number() {
        compare(S.splitUnit("0.52 nm"), ["0.52", "nm"])
        compare(S.splitUnit("1 h 05"), ["1 h 05", ""])
        compare(S.splitUnit("—"), ["—", ""])
    }

    function test_null_is_not_a_known_figure() {
        verify(!S.known(null))
        verify(!S.known(undefined))
        verify(!S.known(NaN))
        verify(S.known(0))
    }

    function test_the_routes_figures_only_while_following() {
        const route = { next: 2, to_next: { distance_m: 1852 }, next_eta_s: 600, remaining_m: 3704, final_eta_s: 3600, vmg_knots: 4.2 }
        compare(S.cell("next_distance", noFigures, route, false, fmt), null)
        compare(S.cell("end_arrival", noFigures, route, false, fmt), null)
        const d = S.cell("next_distance", noFigures, route, true, fmt)
        compare([d.text, d.unit, d.point], ["1.00", "nm", 3])
        compare(S.cell("next_vmg", noFigures, route, true, fmt).label, "VMG")
        verify(S.cell("end_distance", noFigures, route, true, fmt).flag)
        compare(S.cell("end_arrival", noFigures, route, true, fmt).text, "4:15 PM")
    }

    function test_a_figure_without_a_value_keeps_its_place_with_a_dash() {
        compare(S.cell("depth", noFigures, {}, false, fmt).text, "—")
        // Still: the core sends no time to the route point.
        const c = S.cell("next_time", noFigures, { next: 0, next_eta_s: null }, true, fmt)
        compare(c.text, "—")
        const depth = S.cell("depth", { depth: { text: "12.3", unit: "m" } }, {}, false, fmt)
        compare([depth.text, depth.unit], ["12.3", "m"])
    }

    function test_putting_a_figure_in_a_place() {
        // In a place that has one: what was there goes where the new one was.
        compare(S.put(["speed", "depth", "wind"], 0, "wind", 3), ["wind", "depth", "speed"])
        compare(S.put(["speed", "depth"], 1, "course", 3), ["speed", "course"])
        // In an empty place: at the end, from wherever it was.
        compare(S.put(["speed", "depth"], 2, "speed", 3), ["depth", "speed"])
        // Null clears the place.
        compare(S.put(["speed", "depth", "wind"], 1, null, 3), ["speed", "wind"])
        // No more than the strip's places.
        compare(S.put(["a", "b", "c", "d", "e"], 0, "f", 3), ["f", "b", "c"])
    }
}
