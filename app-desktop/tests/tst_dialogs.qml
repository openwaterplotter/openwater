// Tests for the chart's small dialogs and chips, each loaded alone with a stand-in for the core
// (CoreBridge) and for Main.qml's helpers, from a copy of the built module (qml-module.cmake):
//   ctest --test-dir build\desktop-win-test
import QtQuick
import QtTest
import ChartPlotter

Item {
    id: root
    width: 800
    height: 600

    QtObject {
        id: fakeCore
        property var tracks: []
        property var trackStopped: ({})
        property var trackRecording: ({})
        property var renamed: null
        property var routePlan: ({})
        property var meteredAsk: ({})
        property var network: ({})
        property var weather: ({})
        property var charts: ({})
        property var answered: null
        property string notice: ""
        property var settings: ({})
        property string noPosition: ""
        property var positionSignal: ({})
        function trackRename(id, name) { renamed = [id, name] }
        function trackStop(offset) {}
        function meteredAnswer(a) { answered = a }
        property int silenced: 0
        property int acked: 0
        function alarmsSilence() { silenced++ }
        property int mobSilenced: 0
        function mobSilence() { mobSilenced++ }
        property int mobCanceled: 0
        function mobCancel() { mobCanceled++ }
        function aheadAck() { acked++ }
    }
    QtObject {
        id: fakeApp
        property bool recording: false
        function nmText(m) { return (m / 1852).toFixed(1) + " nm" }
        function durationText(s) { return s + " s" }
        function pastTime(unix) { return "earlier" }
        function downloadWind() {}
        property var watched: []
        function unitText(kind, v) { return String(v) }
        function bearingText(d) { return d + "°" }
        function speedText(kn) { return kn + " kn" }
        function clockText(s) { return "at " + s }
        function boatText(m) { return m + " m" }
        function watching(mmsi) { return watched.includes(mmsi) }
        function setWatching(mmsi, on) { watched = on ? watched.concat([mmsi]) : watched.filter(m => m !== mmsi) }
        property var core: fakeCore
        property var wps: [[47.6, -122.4], [47.7, -122.4]]
        property var route: ({ legs: [{ distance_m: 11112 }] })
        property bool timeBarOpen: false
        property color routeColour: "#8e24aa"
        property var ahead: ({})
        property var alarmShip: null
        property string anchorAlarmText: ""
        property string mobAlarmText: ""
        property string mobAwayText: ""
        property var mob: null
        property int mobShown: 0
        function showMob() { mobShown++ }
        function mobElapsed(s) { return s + " s" }
        function mobDistance(m) { return m === undefined ? "—" : m + " m" }
        function mobAge(s) { return s + " s" }
        function timeOfDay(unix) { return "7:12 PM" }
        function positionText(lat, lon) { return lat + ", " + lon }
        property string timerAlarmText: ""
        property string testAlarmText: ""
        property var shipShown: null
        property var tapAt: null
        property bool explainAsked: false
        function alarmText(s) { return s.name + " will pass close" }
        function showShip(mmsi) { shipShown = mmsi }
        function askExplain() {}
        property var watchedShips: []
        property var watchedViews: []
        property int openWatch: 0
        property color shipInk: "green"
        property color shipAlarmInk: "red"
        property color shipLostInk: "gray"
        property var broughtIntoView: null
        property var shownChart: QtObject { function bringIntoView(lat, lon) { fakeApp.broughtIntoView = [lat, lon] } }
    }

    // Every text shown in `item`, top to bottom as declared.
    function words(item) {
        let out = []
        for (const c of item.children) {
            if (!c.visible) continue
            if (c.text !== undefined && c.text !== "") out.push(c.text)
            out = out.concat(words(c))
        }
        return out
    }

    TrackSaved { id: saved; anchors.fill: parent; core: fakeCore; app: fakeApp }
    SignalSpy { id: noticeSpy; target: saved; signalName: "notice" }
    MeteredAsk { id: metered; anchors.fill: parent; core: fakeCore; app: fakeApp }
    NoticeChip { id: chip; core: fakeCore }
    TrackChip { id: trackChip; core: fakeCore; app: fakeApp }
    AlarmCard { id: alarmCard; width: 500; app: fakeApp }
    MobBanner { id: mobBanner; y: 75; width: 500; app: fakeApp; visible: false }
    AheadCard { id: aheadCard; y: 150; width: 500; app: fakeApp }
    WatchList { id: watchList; y: 300; width: 500; app: fakeApp }
    NoPosition { id: noPosition; y: 420; core: fakeCore }
    WordsAndButtons {
        id: wordsAndButtons
        width: 500
        height: implicitHeight
        visible: false
        text: "Charts: 3 charts have updates."
        Rectangle { id: wordsButton; width: 110; height: 44 }
    }
    MobCard { id: mobCard; width: 400; app: fakeApp; visible: false }
    MobTile { id: mobTile; width: 160; height: 160; visible: false }
    SignalSpy { id: mobTileSpy; target: mobTile; signalName: "pressed" }
    ChartJobChip { id: jobChip; x: 520; y: 420; text: "Downloading US5WA22M (2 of 9)" }
    AheadCharts { id: aheadCharts; y: 360; z: 1; visible: false }
    SignalSpy { id: aheadChartsSpy; target: aheadCharts; signalName: "download" }
    RouteBar { id: routeBar; y: 500; app: fakeApp; room: 1000 }
    SignalSpy { id: jobChipSpy; target: jobChip; signalName: "clicked" }
    ShipSection {
        id: shipSection
        x: 520
        width: 260
        app: fakeApp
        ship: ({ mmsi: 366990001, name: "SHIP 1", class: "A", kind: "Cargo ship", doing: "Under way",
                 distance_m: 3704, bearing_deg: 53, cpa_m: 500, tcpa_s: 600, sog_knots: 8, cog_deg: 55,
                 heading_deg: 55, age_s: 4, length_m: 120, beam_m: 20 })
    }

    TestCase {
        name: "TrackSaved"
        when: windowShown

        function init() {
            saved.namedId = ""
            fakeCore.renamed = null
            fakeCore.tracks = [{ id: "a", name: "Old" }]
            noticeSpy.clear()
        }

        function test_the_new_track_is_named_and_can_be_renamed() {
            fakeCore.tracks = [{ id: "a", name: "Old" }, { id: "b", name: "Track 2", length_m: 1852 }]
            fakeCore.trackStopped = { seq: 1, id: "b" }
            compare(saved.namedId, "b")
            verify(saved.visible)
            // Its name is selected, so typing replaces it; Enter renames.
            keyClick(Qt.Key_X)
            keyClick(Qt.Key_Return)
            compare(fakeCore.renamed, ["b", "x"])
            verify(!saved.visible)
        }

        function test_a_stop_with_nothing_kept_is_too_short() {
            fakeCore.trackStopped = { seq: 2 }
            compare(noticeSpy.count, 1)
            compare(noticeSpy.signalArguments[0][0], "The track was too short to keep")
            compare(saved.namedId, "")
        }

        function test_a_save_error_is_said_in_the_cores_words() {
            fakeCore.trackStopped = { seq: 3, error: "The disk is full" }
            compare(noticeSpy.count, 1)
            compare(noticeSpy.signalArguments[0][0], "The disk is full")
            verify(!saved.visible)
        }
    }

    TestCase {
        name: "MeteredAsk"
        when: windowShown

        function cleanup() {
            fakeCore.meteredAsk = {}
            fakeCore.answered = null
        }

        function test_hidden_until_a_download_waits() {
            verify(!metered.visible)
            fakeCore.meteredAsk = { cmd: "charts_get" }
            verify(metered.visible)
        }

        function test_says_how_much() {
            fakeCore.charts = { get_size: 25e6 }
            fakeCore.meteredAsk = { cmd: "charts_get" }
            compare(metered.words(), "These charts are 25 MB.")
            fakeCore.meteredAsk = { cmd: "charts_refresh" }
            compare(metered.words(), "The list of charts is about 10 MB.")
        }

        function test_not_now_on_the_wind_waits_an_hour() {
            fakeCore.meteredAsk = { cmd: "weather_download" }
            const before = Date.now()
            metered.no()
            compare(fakeCore.answered, "no")
            verify(metered.windAskAfter >= before + 3600 * 1000)
        }
    }

    TestCase {
        name: "NoticeChip"
        when: windowShown

        function test_shows_the_cores_notice() {
            fakeCore.notice = "GPS found on USB"
            compare(chip.text, "GPS found on USB")
            chip.show("Another")
            compare(chip.text, "Another")
        }
    }

    TestCase {
        name: "TrackChip"
        when: windowShown

        function test_a_new_recording_forgets_the_stop_question() {
            trackChip.stopAsked = true
            fakeApp.recording = true
            verify(!trackChip.stopAsked)
        }
    }

    TestCase {
        name: "ShipSection"
        when: windowShown

        function test_a_ship_is_laid_out() {
            // Its title, what it's doing, the close pass and its motion: well over one line.
            verify(shipSection.height > 100)
        }
    }

    TestCase {
        name: "ManOverboard"
        when: windowShown

        function cleanup() {
            mobCard.visible = false
            mobTile.visible = false
        }

        function test_the_card_says_the_way_back() {
            mobCard.visible = true
            mobCard.mob = { lat: 47.6, lon: -122.4, since: 1, elapsed_s: 42, distance_m: 120, bearing_deg: 200 }
            const said = words(mobCard)
            for (const w of ["Crew overboard", "42 s", "120 m", "200°", "47.6, -122.4", "Went overboard here, 7:12 PM"])
                verify(said.includes(w), w + " in " + said)
        }
        function test_an_old_position_says_how_old() {
            mobCard.visible = true
            mobCard.mob = { lat: 47.6, lon: -122.4, since: 1, elapsed_s: 42, position_age_s: 25 }
            const said = words(mobCard)
            verify(said.includes("Went overboard near here, 7:12 PM (position 25 s old)"), said)
        }
        function test_without_a_position_it_still_counts() {
            mobCard.visible = true
            mobCard.mob = { since: 1, elapsed_s: 42 }
            const said = words(mobCard)
            verify(said.includes("42 s"))
            verify(said.includes("Went overboard at 7:12 PM. There was no position to mark."), said)
        }
        function test_cancel() {
            mobCard.visible = true
            mobCard.mob = { lat: 47.6, lon: -122.4, since: 1, elapsed_s: 42 }
            fakeCore.mobCanceled = 0
            mouseClick(mobCard, mobCard.width / 2, mobCard.height - 40)
            compare(fakeCore.mobCanceled, 1)
        }
        function test_the_tile_is_all_button_unless_it_is_being_edited() {
            mobTile.visible = true
            mobTileSpy.clear()
            mouseClick(mobTile, 12, 12)
            compare(mobTileSpy.count, 1)
            mobTile.active = false
            mouseClick(mobTile, 80, 80)
            compare(mobTileSpy.count, 1)
            mobTile.active = true
        }
    }

    TestCase {
        name: "AlarmCard"
        when: windowShown

        function init() {
            fakeCore.silenced = 0
            fakeApp.shipShown = null
            fakeApp.anchorAlarmText = ""
            fakeApp.alarmShip = null
        }

        function test_silence() {
            fakeApp.alarmShip = { mmsi: 366990001, name: "SHIP 1" }
            mouseClick(alarmCard, alarmCard.width - 40, alarmCard.height / 2)
            compare(fakeCore.silenced, 1)
        }

        function test_a_tap_on_a_ships_words_opens_its_card() {
            fakeApp.alarmShip = { mmsi: 366990001, name: "SHIP 1" }
            mouseClick(alarmCard, 80, alarmCard.height / 2)
            compare(fakeApp.shipShown, 366990001)
        }

        function test_crew_overboard_doesnt_hide_the_other_alarms() {
            fakeApp.anchorAlarmText = "The anchor is dragging"
            fakeApp.mobAwayText = "Crew overboard, 0:42"
            verify(words(alarmCard).includes("The anchor is dragging"))
            mouseClick(alarmCard, alarmCard.width - 40, alarmCard.height / 2)
            compare(fakeCore.silenced, 1)
            fakeApp.mobAwayText = ""
        }

        function test_the_anchor_alarm_comes_first() {
            fakeApp.alarmShip = { mmsi: 366990001, name: "SHIP 1" }
            fakeApp.anchorAlarmText = "The anchor is dragging"
            mouseClick(alarmCard, 80, alarmCard.height / 2)
            compare(fakeApp.shipShown, null)
        }
    }

    TestCase {
        name: "MobBanner"
        when: windowShown

        function init() {
            fakeCore.silenced = 0
            fakeCore.mobSilenced = 0
            fakeApp.mobShown = 0
            mobBanner.visible = true
        }
        function cleanup() {
            fakeApp.mobAlarmText = ""
            fakeApp.mobAwayText = ""
            fakeApp.mob = null
            mobBanner.visible = false
        }

        function test_silence_is_for_this_alarm_alone() {
            fakeApp.mob = { sounding: true, quiet_in_s: 7, sound_s: 10 }
            fakeApp.mobAlarmText = "Crew overboard"
            verify(words(mobBanner).includes("Silence (7)"))
            mouseClick(mobBanner, mobBanner.width - 40, mobBanner.height / 2)
            compare(fakeCore.mobSilenced, 1)
            compare(fakeCore.silenced, 0)
            compare(fakeApp.mobShown, 0)
        }

        function test_silence_fills_as_the_seconds_go() {
            fakeApp.mob = { sounding: true, quiet_in_s: 4, sound_s: 10 }
            fakeApp.mobAlarmText = "Crew overboard"
            verify(mobBanner.filled >= 0.6 && mobBanner.filled < 0.7, mobBanner.filled)
            tryCompare(mobBanner, "filled", 0.7, 2000)
            fakeApp.mob = { sounding: true, quiet_in_s: 1, sound_s: 10 }
            tryCompare(mobBanner, "filled", 1, 2000)
            fakeApp.mob = { sounding: false, sound_s: 10 }
            compare(mobBanner.filled, 0)
        }

        function test_on_the_other_pages_it_goes_back_to_it() {
            fakeApp.mobAwayText = "Crew overboard, 0:42"
            mouseClick(mobBanner, mobBanner.width - 40, mobBanner.height / 2)
            mouseClick(mobBanner, 80, mobBanner.height / 2)
            compare(fakeApp.mobShown, 2)
            compare(fakeCore.mobSilenced, 0)
        }
    }

    TestCase {
        name: "AheadCard"
        when: windowShown

        function test_ok_acknowledges_and_silence_silences() {
            fakeCore.acked = 0
            fakeCore.silenced = 0
            fakeApp.ahead = { warning: "Rock 0.2 nm ahead", can_ack: true, sounding: false }
            // The buttons' row places a button just shown in the next frame.
            waitForRendering(aheadCard)
            mouseClick(aheadCard, aheadCard.width - 30, aheadCard.height / 2)
            compare(fakeCore.acked, 1)
            // Sounding: Silence first, OK at the end.
            fakeApp.ahead = { warning: "Rock 0.1 nm ahead", can_ack: false, sounding: true }
            waitForRendering(aheadCard)
            mouseClick(aheadCard, aheadCard.width - 40, aheadCard.height / 2)
            compare(fakeCore.silenced, 1)
            compare(fakeCore.acked, 1)
        }

        function test_a_less_detailed_chart_is_said_under_the_warning() {
            fakeApp.ahead = { warning: "Rock ahead", can_ack: true, charts: null }
            verify(!words(aheadCard).some(w => w.startsWith("Less detailed")))
            fakeApp.ahead = { warning: "Rock ahead", can_ack: true, charts: { detail: "less", download: [47.6, -122.4] } }
            verify(words(aheadCard).some(w => w.startsWith("Less detailed")))
            fakeApp.ahead = {}
        }
    }

    TestCase {
        name: "AheadCharts"
        when: windowShown
        function init() { aheadCharts.visible = true }
        function cleanup() { aheadCharts.visible = false; aheadCharts.maxWidth = 400; aheadChartsSpy.clear() }

        function test_download_gives_the_spot() {
            aheadCharts.charts = { detail: "less", download: [47.6, -122.4] }
            waitForRendering(aheadCharts)
            verify(words(aheadCharts).includes("Dangers ahead: less detailed chart here"))
            mouseClick(aheadCharts, aheadCharts.width - 30, aheadCharts.height / 2)
            compare(aheadChartsSpy.count, 1)
            compare(aheadChartsSpy.signalArguments[0][0], 47.6)
            compare(aheadChartsSpy.signalArguments[0][1], -122.4)
        }

        function test_needed_only_while_charts_are_wanting() {
            aheadCharts.charts = { detail: "less", download: [47.6, -122.4] }
            verify(aheadCharts.needed)
            aheadCharts.charts = null
            verify(!aheadCharts.needed)
        }

        function test_no_button_with_nothing_to_download() {
            aheadCharts.charts = { detail: "none", download: null }
            waitForRendering(aheadCharts)
            compare(words(aheadCharts), ["Dangers ahead: no chart here"])
        }

        function test_long_words_wrap_beside_the_button() {
            aheadCharts.charts = { detail: "less", download: [47.6, -122.4] }
            const height = aheadCharts.height
            aheadCharts.maxWidth = 280
            tryVerify(() => aheadCharts.width <= 280)
            tryVerify(() => aheadCharts.height > height)
        }
    }

    TestCase {
        name: "WatchList"
        when: windowShown

        function test_a_tap_opens_a_watched_row_and_brings_the_ship_into_view() {
            fakeApp.watchedViews = [{ mmsi: 366990001, name: "SHIP 1", distance_m: 1852, position: { lat: 48.5, lon: -122.6 } }]
            fakeApp.watchedShips = [366990001]
            waitForRendering(watchList)
            verify(watchList.height >= 44)
            mouseClick(watchList, 100, 22)
            compare(fakeApp.openWatch, 366990001)
            compare(fakeApp.broughtIntoView, [48.5, -122.6])
            // A tap on the open row closes it.
            mouseClick(watchList, 100, 22)
            compare(fakeApp.openWatch, 0)
        }
    }

    TestCase {
        name: "NoPosition"
        when: windowShown

        function test_says_why_in_the_cores_words_with_the_signal_while_looking() {
            fakeCore.noPosition = "Looking for satellites"
            fakeCore.positionSignal = { level: "weak", satellites: 3 }
            const column = noPosition.children[0]
            compare(column.children[0].text, "Looking for satellites")
            verify(column.children[1].visible)
            // No GPS at all: no signal to show.
            fakeCore.positionSignal = {}
            verify(!column.children[1].visible)
        }
    }

    TestCase {
        name: "WordsAndButtons"
        when: windowShown

        function test_the_buttons_go_under_the_words_where_it_is_narrow() {
            const words = wordsAndButtons.children[0]
            const buttonAt = () => wordsButton.mapToItem(wordsAndButtons, 0, 0)
            verify(!wordsAndButtons.narrow)
            verify(words.x + words.width < buttonAt().x)
            compare(wordsAndButtons.height, 44)
            wordsAndButtons.width = 230
            verify(wordsAndButtons.narrow)
            compare(words.width, 230)
            tryVerify(() => buttonAt().y >= words.y + words.height)
            compare(buttonAt().x + wordsButton.width, 230)
        }
    }

    TestCase {
        name: "RouteBar"
        when: windowShown

        // Its times get a digit longer or shorter every so often.
        function test_a_digit_more_or_less_does_not_switch_it_to_and_fro() {
            waitForRendering(routeBar)
            verify(!routeBar.narrow)
            const needs = 1000 - routeBar.spare
            routeBar.room = needs
            verify(!routeBar.narrow)
            routeBar.room = needs - 8
            verify(routeBar.narrow)
            routeBar.room = needs + 8
            verify(routeBar.narrow)
            routeBar.room = needs + 40
            verify(!routeBar.narrow)
            routeBar.room = needs + 8
            verify(!routeBar.narrow)
        }
    }

    TestCase {
        name: "ChartJobChip"
        when: windowShown

        function test_words_too_long_for_it_wrap() {
            const height = jobChip.height
            jobChip.maxWidth = 150
            tryVerify(() => jobChip.width <= 150)
            tryVerify(() => jobChip.height > height)
            jobChip.maxWidth = 400
            tryCompare(jobChip, "height", height)
        }

        function test_a_tap_asks_for_the_chart_manager() {
            waitForRendering(jobChip)
            verify(jobChip.width > 100)
            mouseClick(jobChip, jobChip.width / 2, jobChip.height / 2)
            compare(jobChipSpy.count, 1)
        }
    }
    // A field in a list, and the keyboard button placed at its right end.
    Flickable {
        id: keyList
        x: 520; y: 480; width: 260; height: 100
        contentHeight: 400
        clip: true
        Rectangle { id: keyField; y: 40; width: 200; height: 30 }
    }
    KeyboardButton { id: keyButton; field: null }

    TestCase {
        name: "KeyboardButton"
        when: windowShown

        function test_it_follows_the_field_as_its_list_scrolls() {
            keyButton.field = keyField
            const p = keyField.mapToItem(root, keyField.width, keyField.height / 2)
            compare(keyButton.x, p.x - keyButton.width + 8)
            compare(keyButton.y, p.y - keyButton.height / 2)
            keyList.contentY = 25
            compare(keyButton.y, p.y - 25 - keyButton.height / 2)
            keyField.width = 150
            compare(keyButton.x, p.x - 50 - keyButton.width + 8)
            // Let go: scrolling no longer moves it.
            keyButton.field = null
            keyList.contentY = 0
            compare(keyButton.y, p.y - 25 - keyButton.height / 2)
        }
    }

    // The app's buttons and switches by keyboard: Tab reaches them, Space and Enter
    // press them, a faded one does nothing, and each has a name for a screen reader.
    Row {
        y: 520
        AppButton { id: keyA; text: "First"; property int presses: 0; onClicked: presses++ }
        AppButton { id: keyB; text: "Off"; active: false; property int presses: 0; onClicked: presses++ }
        AppSwitch { id: keySwitch; accessibleName: "Show password"; onToggled: on = !on }
    }
    TestCase {
        name: "AppButton"
        when: windowShown

        function test_keyboard() {
            keyA.forceActiveFocus()
            keyClick(Qt.Key_Space)
            keyClick(Qt.Key_Return)
            compare(keyA.presses, 2)
            compare(keyA.Accessible.name, "First")
            // Tab skips nothing that can be used: the faded button is still in the order, and a
            // press on it does nothing.
            keyClick(Qt.Key_Tab)
            verify(keyB.activeFocus)
            keyClick(Qt.Key_Space)
            compare(keyB.presses, 0)
            keyClick(Qt.Key_Tab)
            verify(keySwitch.activeFocus)
            keyClick(Qt.Key_Space)
            verify(keySwitch.on)
            compare(keySwitch.Accessible.checked, true)
            compare(keySwitch.Accessible.name, "Show password")
        }
        function test_tap() {
            const before = keyA.presses
            mouseClick(keyA)
            compare(keyA.presses, before + 1)
        }
    }

    // Buttons in a dialog that lies over something else that takes taps.
    Item {
        id: overlaid
        x: 620; y: 520
        width: 180; height: 60
        property int behind: 0
        Rectangle { anchors.fill: parent; TapHandler { onTapped: overlaid.behind++ } }
        MouseArea { anchors.fill: parent }
        SettingsPage.RoundButton { id: stepButton; text: "+"; autoRepeat: true; property int steps: 0; onClicked: steps++ }
        AppSwitch { id: overlaidSwitch; x: 60; onToggled: on = !on }
        AppButton { id: overlaidButton; x: 130; width: 48; text: "OK"; property int presses: 0; onClicked: presses++ }
    }
    TestCase {
        name: "TapsInADialog"
        when: windowShown

        function init() {
            overlaid.behind = 0
            stepButton.steps = 0
            overlaidSwitch.on = false
            overlaidButton.presses = 0
        }
        function test_a_tap_stays_on_the_button_data() {
            return [
                { tag: "round button", item: stepButton, taps: () => stepButton.steps },
                { tag: "button", item: overlaidButton, taps: () => overlaidButton.presses },
                { tag: "switch", item: overlaidSwitch, taps: () => overlaidSwitch.on ? 1 : 0 }
            ]
        }
        function test_a_tap_stays_on_the_button(row) {
            mouseClick(row.item)
            compare(row.taps(), 1)
            compare(overlaid.behind, 0)
        }
        function test_a_touch_stays_on_the_button_data() { return test_a_tap_stays_on_the_button_data() }
        function test_a_touch_stays_on_the_button(row) {
            const touch = touchEvent(row.item)
            touch.press(0, row.item).commit()
            touch.release(0, row.item).commit()
            compare(row.taps(), 1)
            compare(overlaid.behind, 0)
        }
        function test_holding_steps_until_the_finger_leaves_it() {
            mousePress(stepButton)
            tryVerify(() => stepButton.steps >= 3)
            mouseMove(stepButton, stepButton.width / 2, -20)
            const steps = stepButton.steps
            wait(300)
            compare(stepButton.steps, steps)
            mouseRelease(stepButton, stepButton.width / 2, -20)
            compare(stepButton.steps, steps)
        }
    }
}
