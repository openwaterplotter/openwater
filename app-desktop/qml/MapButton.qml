// A round button over the chart (zoom, orientation, follow), on every chart (ChartView) and
// wherever the app needs one. One scheme for all of them (docs/09 "Buttons over the chart"):
// light, with every icon in one dark ink; the selected one inverted, dark with a white icon, as
// the chosen option looks in Settings. No orange: that's for the boat and for calls to action.
// Icons are its children and use `ink`; each use names itself (`accessibleName`) for a screen
// reader. AppButton's TapHandler takes the tap for itself (ReleaseWithinBounds), so the map below
// doesn't explain the spot under the button too.
import QtQuick

AppButton {
    id: mapButton
    property bool selected: false
    ink: selected ? Theme.c("#ffffff") : Theme.c("#1b1f24")
    signal tapped()
    onClicked: tapped()
    width: 56; height: 56; radius: 28
    frame: 1
    fill: selected ? Theme.c("#1e2a33") : Theme.c("#f2ffffff")
    border.color: selected ? Theme.c("#1e2a33") : Theme.c("#33000000")
    Accessible.checkable: selected
    Accessible.checked: selected
}
