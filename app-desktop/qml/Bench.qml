// The benchmark (--bench): a figure-of-eight over Puget Sound, or over the chart shown with
// --chart, zooming in and out, with the frames a second top left (docs/dev/desktop.md).
// Main.qml shows it over the stage only for a --bench run.
import QtQuick

Item {
    id: bench
    // Main.qml: map, chartMode, chartBounds, benchMode, frameCounter.
    required property var app

    // `t` runs from 0 to 1 over and over; the map follows it. Changing the map's
    // coordinate or zoom asks for a new frame, so this draws as fast as the GPU allows
    // (capped at the display's refresh rate).
    property real t
    NumberAnimation on t {
        running: bench.visible
        from: 0; to: 1
        duration: 60000
        loops: Animation.Infinite
    }
    onTChanged: {
        // "drag" moves the map by touch strokes sent from main.cpp, not from here.
        if (!bench.visible || bench.app.benchMode === "drag") return
        const a = 2 * Math.PI * t
        if (bench.app.chartMode && bench.app.chartBounds.length === 4) {
            // Stay over the chart: a figure-of-eight across 70 % of its extent, zooming
            // between 13 and 16 (the cell is 1:12,000, about zoom 15-16).
            const [w, s, e, n] = bench.app.chartBounds
            bench.app.map.coordinate = [(s + n) / 2 + 0.35 * (n - s) * Math.sin(2 * a), (w + e) / 2 + 0.35 * (e - w) * Math.sin(a)]
            bench.app.map.zoomLevel = bench.app.benchMode === "pan" ? 15 : 14.5 + 1.5 * Math.sin(3 * a)
            return
        }
        bench.app.map.coordinate = [47.65 + 0.12 * Math.sin(2 * a), -122.45 + 0.15 * Math.sin(a)]
        bench.app.map.zoomLevel = bench.app.benchMode === "pan" ? 12.5 : 12.5 + 1.5 * Math.sin(3 * a)
    }

    // Frames a second, top left.
    Rectangle {
        anchors { top: parent.top; left: parent.left; margins: 8 }
        width: fpsText.implicitWidth + 16
        height: fpsText.implicitHeight + 8
        radius: 4
        color: "#cc000000" // bare color: a measuring tool, not part of the app
        Text {
            id: fpsText
            anchors.centerIn: parent
            color: "white" // bare color
            font.pixelSize: 18
            text: bench.app.frameCounter && !isNaN(bench.app.frameCounter.fps) ? bench.app.frameCounter.fps.toFixed(1) + " fps" : "…"
        }
    }
}
