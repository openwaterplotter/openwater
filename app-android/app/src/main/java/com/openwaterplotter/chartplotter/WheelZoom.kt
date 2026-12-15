// A mouse wheel or touchpad scroll zooms the chart, on a Chromebook or with a mouse plugged in.
// MapLibre's own wheel handling never sees the event inside Compose's AndroidView, so it's done
// here, before the map.
package com.openwaterplotter.chartplotter

import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.pointerInput
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.maps.MapLibreMap

/** Zoom levels per wheel notch (Compose gives a notch as a scroll of 1). */
private const val PER_NOTCH = 0.5

/** Zooms about the middle of the map, like the + and − buttons, so following the boat goes on. */
internal fun Modifier.wheelZoom(map: () -> MapLibreMap?): Modifier = pointerInput(Unit) {
    awaitPointerEventScope {
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            if (event.type != PointerEventType.Scroll) continue
            val dy = event.changes.sumOf { it.scrollDelta.y.toDouble() }
            if (dy == 0.0) continue
            map()?.animateCamera(CameraUpdateFactory.zoomBy(-dy * PER_NOTCH), 150)
            event.changes.forEach { it.consume() }
        }
    }
}
