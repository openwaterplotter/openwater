// Times of day and time zones as the app writes them (setting "units.time"): an hour and minute
// on a 24-hour or 12-hour clock, an hour mark, a zone's offset from UTC and its place, and where a
// day starts in a zone. Pure functions, tested in app-desktop/tests/tst_times.qml.
.pragma library

function two(n) { return (n < 10 ? "0" : "") + n }

// "14:30", or "2:30 PM" on a 12-hour clock (midnight is 12 AM, noon 12 PM).
function hm(h, m, clock12) {
    if (!clock12) return two(h) + ":" + two(m)
    return (h % 12 === 0 ? 12 : h % 12) + ":" + two(m) + (h < 12 ? " AM" : " PM")
}

// An hour mark on a timeline or graph: "14:00", or "2 PM".
function hourMark(h, clock12) {
    return clock12 ? (h % 12 === 0 ? 12 : h % 12) + (h < 12 ? " AM" : " PM") : two(h) + ":00"
}

// "UTC−8", "UTC+5:30", "UTC" for an offset in minutes east of UTC, with a true minus sign.
function utcText(minutes) {
    var a = Math.abs(minutes)
    if (minutes === 0) return "UTC"
    return "UTC" + (minutes > 0 ? "+" : "−") + Math.floor(a / 60) + (a % 60 ? ":" + two(a % 60) : "")
}

// A zone's place in words: "Europe/Paris" is "Paris", "America/Port_of_Spain" "Port of Spain".
function zoneCity(zone) {
    var parts = String(zone).split("/")
    return parts[parts.length - 1].replace(/_/g, " ")
}

// The day around `at` (unix seconds) in a zone: [start, end) in unix seconds. `offsetAt(unix)`
// is the zone's offset east of UTC then, in seconds. Each end takes its own offset, so a day
// the clocks change on is 23 or 25 hours long. Each end's instant is found with the offset at
// `at`, which is right unless the clocks change within an hour of that midnight.
function zoneDay(at, offsetAt) {
    var off = offsetAt(at)
    var midnight = Math.floor((at + off) / 86400) * 86400
    return [midnight - offsetAt(midnight - off), midnight + 86400 - offsetAt(midnight + 86400 - off)]
}
