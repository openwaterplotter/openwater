// Tests for the clock tile (qml/ClockTile.qml) loaded alone: its time, date and offset in another
// time zone, on a 24-hour and a 12-hour clock. Run:
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import ChartPlotter

Item {
    width: 400
    height: 300

    ClockTile {
        id: clock
        anchors.fill: parent
        // 2026-12-11 03:07 UTC.
        at: Date.UTC(2026, 11, 11, 3, 7)
    }

    TestCase {
        name: "ClockTile"
        when: windowShown

        function test_another_zone_reads_its_own_time_and_day() {
            clock.zoneOffset = -8 * 3600
            clock.clock12 = false
            compare(clock.timeText, "19:07")
            compare(clock.dateText, "Thu Dec 10")
            compare(clock.offsetText, "UTC−8")
            clock.clock12 = true
            compare(clock.timeText, "7:07 PM")
        }

        function test_half_hour_zones_and_utc() {
            clock.zoneOffset = 5.5 * 3600
            clock.clock12 = false
            compare(clock.timeText, "08:37")
            compare(clock.offsetText, "UTC+5:30")
            clock.zoneOffset = 0
            compare(clock.timeText, "03:07")
            compare(clock.dateText, "Fri Dec 11")
            compare(clock.offsetText, "UTC")
        }
    }
}
