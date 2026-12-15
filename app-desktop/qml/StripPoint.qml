// A route point's number in a blue disc, as on the route (the speed strip and its card).
import QtQuick

Rectangle {
    property int number: 1
    width: 24; height: 24; radius: 12
    // The route's blue, turned (not kept) so it stays clear at dusk and night, where it goes light
    // and the number dark; kept, it would be dark blue on the dark strip.
    color: Theme.c("#1d4ed8")
    Text { anchors.centerIn: parent; text: parent.number; font.pixelSize: 13; font.bold: true; color: Theme.c("#ffffff") }
}
