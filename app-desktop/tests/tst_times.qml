// Tests for times of day and time zones as the app writes them (qml/Times.js). Run:
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import "../qml/Times.js" as T

TestCase {
    name: "Times"

    function test_24_hour_and_12_hour_clocks() {
        compare(T.hm(14, 30, false), "14:30")
        compare(T.hm(7, 5, false), "07:05")
        compare(T.hm(14, 30, true), "2:30 PM")
        compare(T.hm(0, 15, true), "12:15 AM")
        compare(T.hm(12, 0, true), "12:00 PM")
        compare(T.hm(11, 59, true), "11:59 AM")
    }

    function test_hour_marks() {
        compare(T.hourMark(9, false), "09:00")
        compare(T.hourMark(0, true), "12 AM")
        compare(T.hourMark(12, true), "12 PM")
        compare(T.hourMark(15, true), "3 PM")
    }

    function test_offsets_from_utc() {
        compare(T.utcText(0), "UTC")
        compare(T.utcText(-480), "UTC−8")
        compare(T.utcText(330), "UTC+5:30")
        compare(T.utcText(-570), "UTC−9:30")
        compare(T.utcText(345), "UTC+5:45")
        compare(T.utcText(840), "UTC+14")
    }

    function test_a_zones_place() {
        compare(T.zoneCity("Europe/Paris"), "Paris")
        compare(T.zoneCity("America/Port_of_Spain"), "Port of Spain")
        compare(T.zoneCity("America/Argentina/Buenos_Aires"), "Buenos Aires")
        compare(T.zoneCity("UTC"), "UTC")
    }

    function test_the_day_starts_at_midnight_in_its_zone() {
        const fixed = s => (() => s)
        // 2026-12-11 03:00 UTC is still the 10th in Seattle (UTC−8): its day began at 08:00 UTC
        // on the 10th.
        const at = Date.UTC(2026, 11, 11, 3, 0) / 1000
        compare(T.zoneDay(at, fixed(-8 * 3600)), [Date.UTC(2026, 11, 10, 8, 0) / 1000, Date.UTC(2026, 11, 11, 8, 0) / 1000])
        compare(T.zoneDay(at, fixed(0))[0], Date.UTC(2026, 11, 11) / 1000)
        // In Auckland (UTC+13) it's already the 11th, since 11:00 UTC on the 10th.
        compare(T.zoneDay(at, fixed(13 * 3600))[0], Date.UTC(2026, 11, 10, 11, 0) / 1000)
        // Midnight itself starts its own day.
        const midnight = Date.UTC(2026, 11, 11) / 1000
        compare(T.zoneDay(midnight, fixed(0))[0], midnight)
    }

    function test_a_day_the_clocks_change_on_is_23_or_25_hours() {
        // Seattle: UTC−8 until 2026-03-08 02:00 (10:00 UTC), then UTC−7; back on 2026-11-01
        // 02:00 PDT (09:00 UTC).
        const spring = Date.UTC(2026, 2, 8, 10) / 1000
        const fall = Date.UTC(2026, 10, 1, 9) / 1000
        const seattle = t => (t >= spring && t < fall ? -7 : -8) * 3600
        const march8 = T.zoneDay(Date.UTC(2026, 2, 8, 20) / 1000, seattle)
        compare(march8, [Date.UTC(2026, 2, 8, 8) / 1000, Date.UTC(2026, 2, 9, 7) / 1000])
        const nov1 = T.zoneDay(Date.UTC(2026, 10, 1, 20) / 1000, seattle)
        compare(nov1[1] - nov1[0], 25 * 3600)
    }
}
