// The engine and battery tiles' figures (docs/10 §10.12):
// which parts of an engine a tile can show, each one's scale and zones (normal, danger), and the
// engines and battery banks a boat sends. Pure functions of the values (Signal K's SI units), so
// they're tested on their own (app-desktop/tests/tst_dashlayout.qml).
.pragma library

var C0 = 273.15
var BAR = 100000
var LITRE_H = 0.001 / 3600

// An engine's parts, in the order a tile lists them: the path under propulsion.<id>, a short
// label, the scale (lo, hi; none: text only), the normal zone and the danger zone (from, to), and
// whether danger only counts while the engine runs (a stopped engine has no oil pressure).
// The usual figures for a small diesel; the red line is asked at setup (`hi` of revolutions).
var PARTS = [
    { "id": "revolutions", "label": "RPM", "lo": 0, "hi": null, "danger": "redline" },
    { "id": "temperature", "label": "Temp", "lo": C0 + 40, "hi": C0 + 120,
      "normal": [C0 + 70, C0 + 95], "danger": [C0 + 103, C0 + 120] },
    { "id": "oilPressure", "label": "Oil", "lo": 0, "hi": 7 * BAR,
      "normal": [2 * BAR, 5 * BAR], "danger": [0, 1 * BAR], "whileRunning": true },
    { "id": "alternatorVoltage", "label": "Alternator", "lo": 10, "hi": 16,
      "normal": [13.5, 14.8], "danger": [10, 13], "whileRunning": true },
    { "id": "engineLoad", "label": "Load", "lo": 0, "hi": 1, "danger": [0.9, 1] },
    { "id": "fuel.rate", "label": "Fuel", "lo": 0, "hi": 30 * LITRE_H },
    { "id": "oilTemperature", "label": "Oil temp", "lo": C0 + 40, "hi": C0 + 150,
      "normal": [C0 + 80, C0 + 120], "danger": [C0 + 130, C0 + 150] },
    { "id": "exhaustTemperature", "label": "Exhaust", "lo": C0, "hi": C0 + 700, "danger": [C0 + 550, C0 + 700] },
    { "id": "runTime", "label": "Hours" },
    { "id": "transmission.gear", "label": "Gear" }
]

// What a new engine tile shows (the mockup's three).
var DEFAULT_PARTS = ["revolutions", "temperature", "oilPressure"]

function part(id) {
    for (var i = 0; i < PARTS.length; i++) if (PARTS[i].id === id) return PARTS[i]
    return null
}

// The red line a tile starts with: a generator's runs at 1800 rpm (60 Hz), an engine's about 3600.
function defaultRedline(engineId) {
    return /gen/i.test(String(engineId)) ? 2000 : 3600
}

// One row of an engine tile: where the value sits on its bar (0 to 1; -1: no bar), the zones on
// the bar as fractions ([{from, to, kind: "normal" | "danger"}]), and whether it's in danger.
// `v`: the value in SI units (NaN: not sent); `redlineRpm`: the tile's red line.
function row(partId, v, redlineRpm, running) {
    var p = part(partId)
    var out = { "fraction": -1, "zones": [], "danger": false }
    if (!p || p.lo === undefined) return out
    var lo = p.lo
    // The rpm scale runs a little past the red line, which starts the danger zone.
    var red = Math.max(1, redlineRpm || 3600) / 60
    var hi = p.danger === "redline" ? red * 1.15 : p.hi
    var at = function (x) { return Math.max(0, Math.min(1, (x - lo) / (hi - lo))) }
    var danger = p.danger === "redline" ? [red, hi] : p.danger
    if (p.normal) out.zones.push({ "from": at(p.normal[0]), "to": at(p.normal[1]), "kind": "normal" })
    if (danger) out.zones.push({ "from": at(danger[0]), "to": at(danger[1]), "kind": "danger" })
    if (typeof v !== "number" || isNaN(v)) return out
    out.fraction = at(v)
    var counts = !p.whileRunning || running
    // The danger zone's open end: at or beyond its far edge counts too.
    if (danger && counts) {
        var lowSide = danger[0] <= lo
        out.danger = lowSide ? v < danger[1] : v >= danger[0]
    }
    return out
}

// The ids under `prefix` ("propulsion." or "electrical.batteries.") in a list of paths, in order
// of first appearance: the engines or banks a boat sends.
function idsUnder(paths, prefix) {
    var out = []
    for (var i = 0; i < paths.length; i++) {
        var p = String(paths[i])
        if (p.indexOf(prefix) !== 0) continue
        var id = p.slice(prefix.length).split(".")[0]
        if (id && out.indexOf(id) < 0) out.push(id)
    }
    return out
}

// An engine's or bank's name when the boat doesn't send one.
// A numbered one (as NMEA 2000 gateways send instances) counted from 1, as the core names them
// (vessel::describe): "Engine 2", "Battery 1".
function engineName(id) {
    var s = String(id)
    if (s === "main" || s === "0") return "Engine"
    if (/^\d+$/.test(s)) return "Engine " + (Number(s) + 1)
    if (s === "port") return "Port engine"
    if (s === "starboard") return "Starboard engine"
    if (/^gen/i.test(s)) return "Generator"
    return s.charAt(0).toUpperCase() + s.slice(1) + " engine"
}
function bankName(id) {
    var s = String(id)
    if (s === "start" || s === "starter" || s === "engine") return "Engine battery"
    if (/^\d+$/.test(s)) return "Battery " + (Number(s) + 1)
    return s.charAt(0).toUpperCase() + s.slice(1) + " battery"
}

// "about 11 h left", "about 40 min left": a bank's time remaining in seconds, roughly.
function timeLeft(seconds) {
    if (typeof seconds !== "number" || !(seconds > 0)) return ""
    if (seconds < 3600) return "about " + Math.max(1, Math.round(seconds / 60)) + " min left"
    if (seconds < 48 * 3600) return "about " + Math.round(seconds / 3600) + " h left"
    return "about " + Math.round(seconds / 86400) + " days left"
}
