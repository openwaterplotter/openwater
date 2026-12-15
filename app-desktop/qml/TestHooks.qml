// The scripted steps of a test run (docs/dev/desktop.md, "Test hooks"), each once, a few seconds
// after start: --palette-change, --time-shift, --safety-change, --open-charts and --charts-get.
// Main.qml makes it only when the command line asks for one of them.
import QtQuick

Item {
    id: hooks
    // Main.qml's window: the values from the command line, the core and the timeline.
    required property var app
    // --open-charts: Main.qml opens its chart manager.
    signal openCharts()

    // Switch the colors once, on a running map (a new style).
    Timer {
        running: hooks.app.paletteChangeTo !== ""
        interval: 4000
        onTriggered: hooks.app.core.setSetting("display.palette", hooks.app.paletteChangeTo)
    }
    // Move the timeline once, so tiles that follow it can be checked. Back in time (a graph's
    // past), it waits twice as long as it goes back, for the history.
    Timer {
        running: !isNaN(hooks.app.timeShiftTo)
        interval: 6000 + Math.max(0, -hooks.app.timeShiftTo) * 2000
        onTriggered: hooks.app.setTimeOffset(hooks.app.timeShiftTo)
    }
    // Change the safety depth once, after the chart has loaded.
    Timer {
        running: !isNaN(hooks.app.safetyChangeTo)
        interval: 4000
        onTriggered: hooks.app.core.setSetting("boat.safety_depth", hooks.app.safetyChangeTo)
    }
    // Open the chart manager once the core has its state, and press Get charts.
    Timer {
        running: hooks.app.openChartsAtStart
        interval: 1500
        onTriggered: hooks.openCharts()
    }
    Timer {
        running: hooks.app.getChartsAtStart
        interval: 3000
        onTriggered: hooks.app.core.chartsGet()
    }
}
