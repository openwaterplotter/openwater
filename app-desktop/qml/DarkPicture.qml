import QtQuick

// Dark mode's choices (Settings, Display; Android's DarkPicture, on a wider screen): the same
// chart, in the chart's colors, under light or dark controls; "system" half of each. Drawn on a
// 168 x 112 grid, scaled.
Canvas {
    id: pic
    property string mode: "light"
    onModeChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    Connections { target: Theme; function onChartChanged() { pic.requestPaint() } }

    onPaint: {
        const c = getContext("2d")
        c.reset()
        const u = width / 168
        c.scale(u, u)
        // The chart: water, a shore on the right, the boat.
        c.fillStyle = Theme.m("#cfe2f1")
        c.fillRect(0, 0, 168, 112)
        c.beginPath()
        c.moveTo(120, 0); c.bezierCurveTo(110, 30, 146, 50, 134, 80); c.bezierCurveTo(128, 96, 140, 104, 138, 112)
        c.lineTo(168, 112); c.lineTo(168, 0); c.closePath()
        c.fillStyle = Theme.m("#e4d5a3"); c.fill()
        c.beginPath()
        c.moveTo(84, 44); c.lineTo(92, 64); c.lineTo(84, 59); c.lineTo(76, 64); c.closePath()
        c.fillStyle = Theme.mkeep("#e0201b"); c.fill()

        // The app's own parts in palette p: the rail, a chip at the top, a card at the bottom.
        function controls(p) {
            function round(day, kept, x, y, w, h, r) {
                c.beginPath()
                c.roundedRect(x, y, w, h, r, r)
                c.fillStyle = Theme.at(day, p, kept)
                c.fill()
            }
            round("#1d2830", true, 0, 0, 20, 112, 0)
            for (const y of [14, 32, 50]) round("#c9d3db", true, 6, y, 8, 8, 4)
            round("#ffffff", false, 60, 8, 64, 16, 8)
            round("#141a21", false, 72, 14, 40, 4, 2)
            round("#ffffff", false, 28, 72, 78, 32, 8)
            round("#141a21", false, 36, 80, 52, 5, 2.5)
            round("#4a5560", false, 36, 92, 40, 5, 2.5)
        }
        if (mode === "system") {
            c.save(); c.beginPath(); c.rect(0, 0, 84, 112); c.clip(); controls("day"); c.restore()
            c.save(); c.beginPath(); c.rect(84, 0, 84, 112); c.clip(); controls("dark"); c.restore()
        } else {
            controls(mode === "dark" ? "dark" : "day")
        }
    }
}
