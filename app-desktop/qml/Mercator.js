// Web Mercator as MapLibre draws it (512-pixel tiles): positions as fractions of the world, 0 to
// 1 from the west edge (x) and from the north edge (y), and the world's width in pixels at a
// zoom. Pure functions, tested in app-desktop/tests/tst_mercator.qml.
.pragma library

function worldSize(zoom) { return 512 * Math.pow(2, zoom) }
function mercX(lon) { return (lon + 180) / 360 }
// The same longitude within 180 degrees of `at`, so it can go past 180: for the short way across
// the date line.
function lonNear(lon, at) { return at + ((lon - at) % 360 + 540) % 360 - 180 }
function mercY(lat) {
    var s = Math.sin(lat * Math.PI / 180)
    return 0.5 - Math.log((1 + s) / (1 - s)) / (4 * Math.PI)
}
function lonOf(x) { return x * 360 - 180 }
function latOf(y) { return Math.atan(Math.sinh(Math.PI * (1 - 2 * y))) * 180 / Math.PI }
