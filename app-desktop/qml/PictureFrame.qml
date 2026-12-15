// A picture in a frame: one control for fitting a picture to the room it has,
// zoomed and moved with fingers or a mouse; the dashboard's background and the Picture
// tile both use it. Where the picture sits is three numbers, the same on any screen of the same
// shape, so a setup dialog's small frame and the dashboard's big one show the same part:
//   zoom   1 fills the frame (cut to it); less shows more of it, down to all of it (any number
//          below that, e.g. 0, means "all of it"); up to 5.
//   px, py the point of the picture (0..1 across and down) at the frame's center; kept so the
//          picture never leaves a gap it could cover.
// `interactive`: a drag moves it, a pinch or the mouse wheel zooms it (about the fingers or the
// pointer), and `moved` gives the new numbers when the hand lets go.
//
// The gesture's numbers live in `lz/lx/ly` while a hand is on it, and follow the properties
// otherwise.
import QtQuick

Item {
    id: frame
    property url source: ""
    property real zoom: 1
    property real px: 0.5
    property real py: 0.5
    property bool interactive: false
    signal moved(real zoom, real px, real py)
    readonly property int status: picture.status
    clip: true

    readonly property real maxZoom: 5
    readonly property real loadSide: Math.min(3000, Math.max(256, Math.max(width, height) * 2))
    // The picture's shape, from the loaded image (its size there is only for memory).
    readonly property real iw: Math.max(1, picture.implicitWidth)
    readonly property real ih: Math.max(1, picture.implicitHeight)
    readonly property real cover: Math.max(width / iw, height / ih)
    readonly property real minZoom: Math.min(width / iw, height / ih) / cover

    // Live numbers: the properties', or the gesture's while a hand is on it.
    property bool handling: false
    property real lz: 1
    property real lx: 0.5
    property real ly: 0.5
    readonly property real sz: clampZoom(handling ? lz : zoom)
    readonly property real dw: iw * cover * sz
    readonly property real dh: ih * cover * sz
    readonly property real cx: clampAlong(handling ? lx : px, dw, width)
    readonly property real cy: clampAlong(handling ? ly : py, dh, height)

    function clampZoom(v) { return Math.max(minZoom, Math.min(maxZoom, isFinite(v) ? v : 1)) }
    // Bigger than the frame along this way: kept covering it; smaller: centered.
    function clampAlong(v, shown, room) {
        if (shown <= room + 0.5) return 0.5
        const m = room / 2 / shown
        return Math.max(m, Math.min(1 - m, isFinite(v) ? v : 0.5))
    }
    function begin() {
        if (handling) return
        lz = sz; lx = cx; ly = cy
        handling = true
    }
    function finish() {
        if (!handling) return
        const nz = sz, nx = cx, ny = cy
        handling = false
        moved(nz, nx, ny)
    }
    // Zoom to `nz`, keeping the picture's point under (fx, fy) in the frame where it is.
    function zoomAt(nz, fx, fy) {
        const ux = lx + (fx - width / 2) / dw, uy = ly + (fy - height / 2) / dh
        lz = clampZoom(nz)
        const ndw = iw * cover * lz, ndh = ih * cover * lz
        lx = clampAlong(ux - (fx - width / 2) / ndw, ndw, width)
        ly = clampAlong(uy - (fy - height / 2) / ndh, ndh, height)
    }

    Image {
        id: picture
        x: frame.width / 2 - frame.cx * frame.dw
        y: frame.height / 2 - frame.cy * frame.dh
        width: frame.dw
        height: frame.dh
        source: frame.source
        fillMode: Image.Stretch
        asynchronous: true
        smooth: true
        // Loaded no bigger than needed (a phone photo is 12 megapixels; the Pi has 2 GB): about
        // twice the frame's longer side, so zooming in stays sharp enough; the shape is kept.
        sourceSize.width: frame.loadSide
        sourceSize.height: frame.loadSide
    }

    // A drag moves it.
    DragHandler {
        id: drag
        enabled: frame.interactive
        target: null
        // The dialog it sits in doesn't scroll instead.
        grabPermissions: PointerHandler.CanTakeOverFromAnything
        property real fromX: 0.5
        property real fromY: 0.5
        // From the finger's place in the frame (`centroid.position`, through a turned picture,
        // the F10R), not `translation`, which is in the window's unturned pixels.
        property point start
        onActiveChanged: {
            if (active) { frame.begin(); fromX = frame.lx; fromY = frame.ly; start = centroid.position }
            else if (!pinch.active) frame.finish()
        }
        onCentroidChanged: {
            if (!active || pinch.active) return
            const p = centroid.position
            frame.lx = frame.clampAlong(fromX - (p.x - start.x) / frame.dw, frame.dw, frame.width)
            frame.ly = frame.clampAlong(fromY - (p.y - start.y) / frame.dh, frame.dh, frame.height)
        }
    }
    // Two fingers zoom it about them, and move it as they move.
    PinchHandler {
        id: pinch
        enabled: frame.interactive
        target: null
        grabPermissions: PointerHandler.CanTakeOverFromAnything
        property real fromZ: 1
        property point last
        onActiveChanged: {
            if (active) {
                frame.begin()
                fromZ = frame.lz
                last = centroid.position
            } else frame.finish()
        }
        onActiveScaleChanged: if (active) frame.zoomAt(fromZ * activeScale, centroid.position.x, centroid.position.y)
        onCentroidChanged: {
            if (!active) return
            const p = centroid.position
            frame.lx = frame.clampAlong(frame.lx - (p.x - last.x) / frame.dw, frame.dw, frame.width)
            frame.ly = frame.clampAlong(frame.ly - (p.y - last.y) / frame.dh, frame.dh, frame.height)
            last = p
        }
    }
    // The wheel zooms about the pointer; the numbers go out once it rests.
    WheelHandler {
        enabled: frame.interactive
        target: null
        onWheel: (event) => {
            frame.begin()
            frame.zoomAt(frame.lz * Math.pow(1.15, event.angleDelta.y / 120), point.position.x, point.position.y)
            wheelRest.restart()
        }
    }
    Timer { id: wheelRest; interval: 400; onTriggered: frame.finish() }
}
