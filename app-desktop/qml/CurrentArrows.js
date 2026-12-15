// Thins the current arrows the core sends (GeoJSON points with `kn` and `trend`) so none are
// closer than `spacing` pixels on the screen at a zoom: in a channel with many stations they'd
// pile into a tangle at zoom 10. Where several would touch, the strongest current is kept, slack
// last. Pure functions, tested in app-desktop/tests/tst_currentarrows.qml.
.pragma library
.import "Mercator.js" as M

// The GeoJSON text with the arrows that are kept; text that isn't a feature collection unchanged.
function thin(json, zoom, spacing) {
    var fc
    try { fc = JSON.parse(json) } catch (e) { return json }
    if (!fc || !fc.features) return json
    var w = M.worldSize(zoom)
    var strength = function (f) { return f.properties.trend === "slack" ? -1 : (f.properties.kn || 0) }
    var sorted = fc.features.slice().sort(function (a, b) { return strength(b) - strength(a) })
    // A grid of cells `spacing` wide: an arrow too close to another is in its cell or the 8 round it.
    var kept = [], grid = {}
    for (var k = 0; k < sorted.length; k++) {
        var f = sorted[k]
        var c = f.geometry && f.geometry.coordinates
        if (!c) continue
        var x = M.mercX(c[0]) * w, y = M.mercY(c[1]) * w
        var gx = Math.floor(x / spacing), gy = Math.floor(y / spacing)
        var near = false
        for (var i = gx - 1; i <= gx + 1 && !near; i++) {
            for (var j = gy - 1; j <= gy + 1 && !near; j++) {
                var there = grid[i + "," + j] || []
                for (var n = 0; n < there.length; n++) {
                    if (Math.hypot(there[n][0] - x, there[n][1] - y) < spacing) { near = true; break }
                }
            }
        }
        if (near) continue
        var key = gx + "," + gy
        ;(grid[key] = grid[key] || []).push([x, y])
        kept.push(f)
    }
    fc.features = kept
    return JSON.stringify(fc)
}
