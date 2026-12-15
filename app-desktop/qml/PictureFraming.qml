// Where a picture sits in its frame (the background's and a Picture tile's):
// the frame small, its shape the screen's or the tile's, the picture in it to drag, pinch or
// wheel. No buttons for all of it or filled: the hand does that.
// `framed([zoom, px, py])` when it's moved.
import QtQuick

Column {
    id: framing
    property real aspect: 1
    property url source: ""
    property var frame: [0, 0.5, 0.5]
    // A caption over it, as the tile has one.
    property string caption: ""
    signal framed(var f)
    spacing: 8
    ImageTile {
        // As large as fits in about 360 × 240.
        width: Math.min(framing.width, 360, 240 * framing.aspect)
        height: width / framing.aspect
        anchors.horizontalCenter: parent.horizontalCenter
        radius: 6
        border.width: 1
        source: framing.source
        zoom: framing.frame[0]
        px: framing.frame[1]
        py: framing.frame[2]
        caption: framing.caption
        interactive: true
        onMoved: (z, x, y) => framing.framed([Math.round(z * 1000) / 1000, Math.round(x * 1000) / 1000, Math.round(y * 1000) / 1000])
    }
    Text {
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: "Drag the picture to move it. Pinch, or turn the mouse wheel, to zoom."
        font.pixelSize: 14
        color: Theme.c("#5b6670")
    }
}
