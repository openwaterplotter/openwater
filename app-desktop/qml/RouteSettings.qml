// The route's Settings dialog (opened from the route bar): the boat's usual speed and fuel burn
// for the route's time and fuel before following (the same two values as in Settings → Boat),
// Save, Reload and Delete. Deleting the route is here, not beside a route point: it's reachable
// wherever the route is on the chart, and harder to do by mistake, so it asks first; only before
// following, as the route bar's Settings button isn't there while following. Reload ("a poor
// man's undo") puts the saved route back in place of the changes since, asked first.
import QtQuick

Rectangle {
    id: routeSettings
    required property var app
    // Each asked first; asking one closes the other.
    property bool deleteAsked: false
    property bool reloadAsked: false
    // Says "Reloaded." until the dialog closes.
    property bool justReloaded: false
    onReloadAskedChanged: if (reloadAsked) deleteAsked = false
    onDeleteAskedChanged: if (deleteAsked) reloadAsked = false
    function reset() { deleteAsked = false; reloadAsked = false; justReloaded = false }

    color: Theme.keep("#66000000")
    TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: routeSettings.app.estimatesOpen = false }
    Rectangle {
        anchors.centerIn: parent
        width: Math.min(460, parent.width - 32)
        height: Math.min(parent.height - 24, estimatesColumn.implicitHeight + 40)
        radius: 16
        color: Theme.c("#ffffff")
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds }
        MouseArea { anchors.fill: parent; acceptedButtons: Qt.NoButton; onWheel: wheel => wheel.accepted = true }
        Column {
            id: estimatesColumn
            anchors { left: parent.left; right: parent.right; top: parent.top; margins: 20 }
            spacing: 12
            Item {
                width: parent.width
                height: 40
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Route settings"; font.pixelSize: 22; font.bold: true; color: Theme.c("#1b1f24")
                }
                // Closes it, as on the tap card.
                Rectangle {
                    anchors { right: parent.right; rightMargin: -10; verticalCenter: parent.verticalCenter }
                    width: 48; height: 48; radius: 24
                    color: estimatesCloseTap.pressed ? Theme.c("#1a000000") : "transparent"
                    Text { anchors.centerIn: parent; text: "✕"; font.pixelSize: 22; color: Theme.c("#1b1f24") }
                    TapHandler { id: estimatesCloseTap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: routeSettings.app.estimatesOpen = false }
                }
            }
            Text {
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 14
                color: Theme.c("#5b6670")
                text: "Used for estimates before following."
            }
            Repeater {
                model: [
                    { "key": "boat.cruise_speed", "label": "Average speed" },
                    { "key": "boat.fuel_per_hour", "label": "Fuel burned per hour" }
                ]
                Column {
                    id: stepper
                    required property var modelData
                    readonly property var def: routeSettings.app.core.settingsSchema.find(d => d.key === modelData.key)
                    readonly property real value: routeSettings.app.core.settings[modelData.key] ?? (def ? def.default : 0)
                    width: estimatesColumn.width
                    spacing: 4
                    Text { text: stepper.modelData.label; font.pixelSize: 15; color: Theme.c("#5b6670") }
                    Row {
                        spacing: 12
                        SettingsPage.RoundButton { text: "−"; autoRepeat: true; onClicked: routeSettings.app.stepLength(stepper.def, -1) }
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 150
                            horizontalAlignment: Text.AlignHCenter
                            font.pixelSize: 22
                            font.bold: true
                            color: Theme.c("#1b1f24")
                            text: stepper.modelData.key === "boat.cruise_speed" ? routeSettings.app.speedText(stepper.value)
                                  : stepper.value === 0 ? "Not set" : routeSettings.app.fuelRateText(stepper.value)
                        }
                        SettingsPage.RoundButton { text: "+"; autoRepeat: true; onClicked: routeSettings.app.stepLength(stepper.def, 1) }
                    }
                }
            }
            // Saving (ADR-0009): Save updates the saved route it came from or
            // was saved to (and has nothing to do while nothing has changed); the first time,
            // and Save as, ask for a name. Opening is in Storage. Below a line, the saved
            // route's name; "Saved" only right after saving, until the dialog closes.
            Rectangle { width: parent.width; height: 1; color: Theme.c("#dde3e8") }
            Text {
                visible: !!routeSettings.app.linkedRoute
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 17
                font.bold: true
                color: Theme.c("#1b1f24")
                text: routeSettings.app.linkedRoute ? routeSettings.app.linkedRoute.name : ""
            }
            Text {
                visible: text !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 15
                color: (routeSettings.app.routeJustSaved || routeSettings.justReloaded) && !routeSettings.app.core.routeUnsaved
                       ? Theme.c("#5b6670") : Theme.c("#b45309")
                text: routeSettings.app.routeJustSaved && !routeSettings.app.core.routeUnsaved ? "Saved."
                      : routeSettings.justReloaded && !routeSettings.app.core.routeUnsaved ? "Reloaded."
                      : routeSettings.app.linkedRoute && routeSettings.app.core.routeUnsaved ? "Changed since it was saved." : ""
            }
            Flow {
                width: parent.width
                spacing: 10
                DialogButton {
                    text: "Save"
                    active: !routeSettings.app.linkedRoute || routeSettings.app.core.routeUnsaved
                    onClicked: {
                        if (!routeSettings.app.linkedRoute) { routeSettings.app.askRouteName(); return }
                        routeSettings.app.core.routeSave(-new Date().getTimezoneOffset())
                        routeSettings.app.routeJustSaved = true
                    }
                }
                DialogButton {
                    text: "Save as"
                    onClicked: routeSettings.app.askRouteName()
                }
                // Only with changes to undo, and not while following (the route is locked).
                DialogButton {
                    visible: !!routeSettings.app.linkedRoute && routeSettings.app.core.routeUnsaved && !routeSettings.app.routeFollowing
                    text: routeSettings.reloadAsked ? "Confirm reload" : "Reload"
                    ink: routeSettings.reloadAsked ? Theme.c("#b42318") : Theme.c("#1b1f24")
                    onClicked: {
                        if (!routeSettings.reloadAsked) { routeSettings.reloadAsked = true; return }
                        routeSettings.app.core.routeOpen(routeSettings.app.linkedRoute.id)
                        routeSettings.app.selectedWp = -1
                        routeSettings.app.tapAt = null
                        routeSettings.reloadAsked = false
                        routeSettings.app.routeJustSaved = false
                        routeSettings.justReloaded = true
                    }
                }
            }
            Text {
                visible: routeSettings.reloadAsked
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 16
                font.bold: true
                color: Theme.c("#b42318")
                text: "Reload the saved route? The changes since you saved it are lost."
            }
            Text {
                visible: routeSettings.app.core.savedError !== ""
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 14
                color: Theme.c("#b42318")
                text: routeSettings.app.core.savedError
            }
            Text {
                visible: routeSettings.deleteAsked
                width: parent.width
                wrapMode: Text.WordWrap
                font.pixelSize: 16
                font.bold: true
                color: Theme.c("#b42318")
                text: !routeSettings.app.linkedRoute
                      ? "Clear all " + routeSettings.app.wps.length + " route points? They aren't saved, so this can't be undone."
                      : routeSettings.app.core.routeUnsaved
                      ? "Clear the route from the chart? It stays in Storage, but the changes since you saved it are lost."
                      : "Clear the route from the chart? It stays in Storage."
            }
            Item {
                width: parent.width
                height: 48
                Rectangle {
                    width: doneText.implicitWidth + 48
                    height: 48
                    radius: 8
                    color: Theme.c("#1e2a33")
                    Text {
                        id: doneText
                        anchors.centerIn: parent
                        text: routeSettings.deleteAsked ? "Keep it" : routeSettings.reloadAsked ? "Keep changes" : "Done"
                        font.pixelSize: 17
                        color: Theme.c("white")
                    }
                    TapHandler {
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: {
                            if (routeSettings.deleteAsked) routeSettings.deleteAsked = false
                            else if (routeSettings.reloadAsked) routeSettings.reloadAsked = false
                            else routeSettings.app.estimatesOpen = false
                        }
                    }
                }
                DialogButton {
                    anchors.right: parent.right
                    // Asking: the same button confirms what the question says.
                    text: routeSettings.deleteAsked ? "Confirm" : "Clear route"
                    ink: Theme.c("#b42318")
                    onClicked: {
                        if (!routeSettings.deleteAsked) {
                            routeSettings.deleteAsked = true
                            return
                        }
                        routeSettings.app.core.routeClear()
                        routeSettings.app.selectedWp = -1
                        routeSettings.app.tapAt = null
                        routeSettings.app.estimatesOpen = false
                    }
                }
            }
        }
    }
}
