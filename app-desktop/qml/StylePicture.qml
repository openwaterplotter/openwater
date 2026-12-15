// A dashboard's style as it would look (Android's StylePicture, in its 112 × 72): `choice` is
// the setting and its value, as "background/apart". Light and Dark are always those (gray at
// dusk and night: white would dazzle); the rest in the dashboard's own tile colors.
import QtQuick

Item {
    id: stylePicture
    required property var page
    property string choice: ""
    clip: true
    // The background picture, framed as it is behind the tiles.
    ImageTile {
        visible: stylePicture.choice === "background/picture" && page.styleHasPicture
        anchors.fill: parent
        radius: 14
        border.width: 0
        source: visible ? page.pictureUrl(page.style.picture) : ""
        zoom: page.backgroundFrame[0]
        px: page.backgroundFrame[1]
        py: page.backgroundFrame[2]
    }
    Canvas {
        anchors.fill: parent
        readonly property string key: [stylePicture.choice, page.tilePalette, Theme.palette, page.styleBackground, width, height].join("|")
        onKeyChanged: requestPaint()
        onPaint: {
            const g = getContext("2d")
            g.reset()
            const u = width / 112
            const p = page.tilePalette
            const day = Theme.palette === "day"
            const at = (c) => String(Theme.at(c, p, false))
            const kept = (c) => String(Theme.keep(c))
            let tile, ink, edge, apart
            if (stylePicture.choice === "colors/light") {
                tile = kept(day ? "#ffffff" : "#8b96a0"); ink = kept("#141a21")
                edge = kept(day ? "#c5cdd4" : "#5b6670"); apart = kept(day ? "#e6eaee" : "#6b7680")
            } else if (stylePicture.choice === "colors/dark") {
                tile = kept("#171819"); ink = kept("#d5dde4"); edge = kept("#4a555f"); apart = kept("#2b3237")
            } else {
                tile = at("#ffffff"); ink = at("#141a21"); edge = at("#8b96a0"); apart = at("#d3dae0")
            }
            const small = at("#4a5560")
            // Rounded, clipped to the picture's own corners.
            g.save()
            g.beginPath()
            g.roundedRect(0, 0, width, height, 14, 14)
            g.clip()
            function box(c, x, y, w, h, r, line) {
                g.beginPath()
                g.roundedRect(x * u, y * u, w * u, h * u, r * u, r * u)
                if (line) { g.lineWidth = line * u; g.strokeStyle = c; g.stroke() }
                else { g.fillStyle = c; g.fill() }
            }
            function fill(c) { g.fillStyle = c; g.fillRect(0, 0, width, height) }
            function two(x, y, w, h, gap) {
                for (let i = 0; i < 2; i++) {
                    const left = x + i * (w + gap)
                    box(tile, left, y, w, h, 6)
                    box(edge, left, y, w, h, 6, 1)
                    box(ink, left + w / 2 - 10, y + h / 2 - 5, 20, 10, 3)
                }
            }
            function words(s, x, y, size, c, bold) {
                g.font = (bold ? "bold " : "") + Math.round(size * u) + "px sans-serif"
                g.fillStyle = c
                g.textAlign = "center"
                g.textBaseline = "middle"
                g.fillText(s, x * u, y * u)
            }
            switch (stylePicture.choice) {
            case "colors/light": case "colors/dark":
                fill(page.styleBackground === "tiles" ? tile : apart); two(11, 12, 42, 48, 6); break
            case "background/tiles": fill(tile); two(11, 12, 42, 48, 6); break
            case "background/apart": fill(apart); two(11, 12, 42, 48, 6); break
            case "background/picture": two(11, 12, 42, 48, 6); break
            case "labels/full": fill(tile); words("Speed over ground", 56, 24, 9.5, small, false); words("6.2", 56, 47, 26, ink, true); break
            case "labels/short": fill(tile); words("SOG", 56, 22, 13, small, false); words("6.2", 56, 47, 26, ink, true); break
            case "layout/standard": fill(tile); words("Depth", 56, 22, 12, small, false); words("49", 56, 47, 24, ink, true); break
            case "layout/far": fill(tile); words("Depth", 56, 19, 20, small, false); words("49", 56, 48, 34, ink, true); break
            // Tiles that stop short of the screen's edges, and stretched to them.
            case "size/made": fill(apart); two(8, 8, 28, 36, 4); break
            case "size/fill": fill(apart); two(5, 5, 49, 62, 4); break
            }
            g.restore()
        }
    }
}
