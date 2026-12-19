// The app's colours in the boat's palette: day, dusk or night (FR-CHT-005). Every colour in
// the QML is written as its day colour, through one of two functions:
//   Theme.c("#f4f6f8")     most colours: by dusk and night, light turns dark and dark light
//                          (backgrounds, text, the chart's own colours);
//   Theme.keep("#ea580c")  dark surfaces and accents: same lightness, only dimmed (the rail,
//                          orange buttons and the white on them, status lights, own-ship).
// The rules are in the core (core/enc/src/palette.rs), shared with the chart styles and,
// later, Android.
//
// A singleton. QML records every property a binding reads, even inside functions, so changing
// `palette` re-runs every colour binding in the app, and the screens recolour at once.
pragma Singleton
import QtQuick

QtObject {
    // The chart's colors: "day", "dusk" or "night", the setting display.palette (Main.qml binds
    // it). The boat's.
    property string chart: "day"
    // Dark mode (as Android): this screen's "system", "light" or "dark"
    // (display.dark_mode), and whether Windows is in its dark mode (Main.qml binds both).
    property string darkMode: "system"
    property bool systemDark: false
    // The app's own screens: the chart's colors, or "dark" for Day in dark mode (the core's
    // Palette::Dark: dusk's dark backgrounds, brighter text). The chart stays in its day colors,
    // and so does what's drawn on it: written m() and mkeep() (ChartView, the map's icons).
    readonly property string palette: chart === "day" && (darkMode === "dark" || (darkMode === "system" && systemDark)) ? "dark" : chart
    // The C++ side that applies the core's rules (ChartStyles), set by Main.qml.
    property var styles: null

    // The alarm's red and the words on it (AlarmCard, AheadCard; FR-CHT-005, #12). The night
    // palette halves every kept color, white and red alike, which would leave white on the red at
    // about 2:1; at night the words are night's brightest text (black turned around) instead,
    // about 3.7:1 on the dark red, where a night card's text is about 3.9:1. Android's
    // LookRedFill and LookAlarmInk.
    readonly property color alarmFill: palette === "night" ? keep("#460c08") : keep("#b42318")
    readonly property color alarmInk: palette === "night" ? c("#000000") : keep("white")

    function c(day) { return convert(day, false) }
    function keep(day) { return convert(day, true) }
    // In the chart's colors: what's drawn on the chart or to match it.
    function m(day) { return at(day, chart, false) }
    function mkeep(day) { return at(day, chart, true) }
    // In a given palette instead of the app's: a dashboard styled dark uses dusk's colours in the
    // day. `kept` as for keep().
    function at(day, p, kept) {
        const s = styles
        return p === "day" || !s ? day : s.colour(day, p, kept)
    }
    function convert(day, kept) {
        const p = palette
        const s = styles
        return p === "day" || !s ? day : s.colour(day, p, kept)
    }
}
