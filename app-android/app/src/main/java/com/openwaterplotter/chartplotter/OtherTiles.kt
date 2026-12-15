package com.openwaterplotter.chartplotter

import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

// The last tiles, as the desktop's: Text (a message the user typed), This
// plotter (this device's CPU, memory and storage, chartcore::system) and Picture (a picture the
// user chose, kept in the app's pictures folder, pictures.rs, and framed by hand).

private val Ink get() = tc(0xFF1B1F24)
private val Soft get() = tc(0xFF5B6670)
private val Dark get() = tc(0xFF1E2A33)

/**
 * A message, as large as fits the tile (or a size chosen), with its heading over it if it has
 * one; left, centered or right. Without a box, the words sit on the dashboard itself.
 */
@Composable
internal fun TextTile(t: JSONObject, palette: String, far: Boolean, labelAlign: String, border: Float, h: Float) {
    val density = LocalDensity.current
    val message = t.optString("text")
    val heading = t.optString("label")
    val chosen = t.optInt("size", 0)
    val align = when (t.optString("shape")) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center }
    Column(Modifier.fillMaxSize().padding((10 + border).dp)) {
        if (heading.isNotEmpty()) Text(
            heading, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { (if (far) (h * 0.14f).coerceIn(16f, 40f) else (h * 0.1f).coerceIn(13f, 20f)).dp.toSp() },
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) tcIn(0xFF1B1F24, palette) else tcIn(0xFF5B6670, palette),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            val text = message.ifEmpty { "No message yet" }
            // As large as fits: the largest size whose wrapped lines fit, found by halving.
            val size = if (chosen > 0) chosen.toFloat() else fitSize(text, maxWidth.value, maxHeight.value)
            Text(
                text, Modifier.fillMaxWidth(), textAlign = align, lineHeight = with(density) { (size * 1.1f).dp.toSp() },
                fontSize = with(density) { size.dp.toSp() }, overflow = TextOverflow.Ellipsis,
                color = if (message.isNotEmpty()) tcIn(0xFF1B1F24, palette) else tcIn(0xFF8C96A0, palette),
            )
        }
    }
}

/**
 * The largest size (dp) at which `text`, wrapped at words, fits w x h: about 0.55 of the size a
 * character, 1.1 a line.
 */
private fun fitSize(text: String, w: Float, h: Float): Float {
    fun fits(s: Float): Boolean {
        val perLine = max(1, (w / (s * 0.55f)).toInt())
        var lines = 0
        for (para in text.split('\n')) {
            var n = 0
            var count = 1
            for (word in para.split(' ')) {
                val l = word.length
                if (l > perLine) return false
                if (n == 0) n = l else if (n + 1 + l <= perLine) n += 1 + l else { count++; n = l }
            }
            lines += count
        }
        return lines * s * 1.1f <= h
    }
    var lo = 10f
    var hi = min(160f, h)
    if (!fits(lo)) return lo
    while (hi - lo > 0.5f) { val m = (lo + hi) / 2; if (fits(m)) lo = m else hi = m }
    return lo
}

/**
 * This device's own state, from the core's samples: a ring each for CPU, memory and storage,
 * and under them the CPU's temperature and, on a Raspberry Pi, its power. A ring turns amber from
 * 75 % and red from 90 %; the temperature amber from 70 °C and red from 80 °C.
 */
@Composable
internal fun PlotterTile(t: JSONObject, values: Map<String, JSONObject>, units: DashUnits, palette: String, far: Boolean, labelAlign: String, border: Float, h: Float) {
    val density = LocalDensity.current
    fun v(p: String) = values["environment.plotter.$p"]
    fun ratio(x: JSONObject?) = (x?.opt("value") as? Number)?.toFloat()?.coerceIn(0f, 1f) ?: -1f
    val stale = listOf(v("cpu.utilisation"), v("memory.utilisation")).any { it?.optBoolean("stale") == true }
    val rings = listOf("CPU" to ratio(v("cpu.utilisation")), "Memory" to ratio(v("memory.utilisation")), "Storage" to ratio(v("disk.utilisation")))
    val tempV = v("cpu.temperature")
    val tempText = units.shown(tempV).let { if (tempV == null || it.text == "--") "" else it.text + if (it.unit.isNotEmpty()) " " + it.unit else "" }
    val celsius = ((tempV?.opt("value") as? Number)?.toDouble() ?: 273.15) - 273.15
    val power = v("power")?.opt("value") as? String ?: ""
    fun c(day: Long) = tcIn(day, palette)
    fun level(x: Float) = if (stale) c(0xFF9AA3AB) else if (x >= 0.9f) c(0xFFD92D20) else if (x >= 0.75f) c(0xFFE0A100) else c(0xFF16A34A)
    Column(Modifier.fillMaxSize().padding((8 + border).dp)) {
        Text(
            t.optString("label").ifEmpty { "This plotter" }, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis,
            fontSize = with(density) { (if (far) (h * 0.12f).coerceIn(16f, 40f) else (h * 0.09f).coerceIn(13f, 20f)).dp.toSp() },
            fontWeight = if (far) FontWeight.Bold else FontWeight.Normal,
            color = if (far) c(0xFF1B1F24) else c(0xFF5B6670),
            textAlign = when (labelAlign) { "left" -> TextAlign.Left; "right" -> TextAlign.Right; else -> TextAlign.Center },
        )
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = 4.dp)) {
            val areaW = maxWidth.value
            val areaH = maxHeight.value
            val small = minOf(if (far) 24f else 17f, areaH * 0.1f, areaW * 0.06f).coerceAtLeast(11f)
            val gap = areaW * 0.05f
            val bottomLine = listOf(tempText, if (power.isEmpty()) "" else if (power == "OK") "Power OK" else power).filter { it.isNotEmpty() }
            val d = max(10f, min((areaW - 2 * gap) / 3, areaH - small * 1.4f - if (bottomLine.isNotEmpty()) small * 1.5f + 8 else 4f))
            fun sp(x: Float) = with(density) { x.dp.toSp() }
            Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                Row(horizontalArrangement = Arrangement.spacedBy(gap.dp)) {
                    for ((name, x) in rings) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Box(Modifier.size(d.dp), contentAlignment = Alignment.Center) {
                                val track = c(0xFFD5DBE0)
                                val col = level(x)
                                Canvas(Modifier.fillMaxSize()) {
                                    val w = max(4.dp.toPx(), size.width * 0.09f)
                                    val r = size.width / 2 - w / 2 - 1
                                    val tl = Offset(size.width / 2 - r, size.height / 2 - r)
                                    val s = androidx.compose.ui.geometry.Size(2 * r, 2 * r)
                                    drawArc(track, 0f, 360f, false, tl, s, style = Stroke(w))
                                    if (x > 0) drawArc(col, -90f, 360f * min(0.999f, x), false, tl, s, style = Stroke(w, cap = StrokeCap.Round))
                                }
                                val text = if (x >= 0) "${(x * 100).roundToInt()}%" else "--"
                                Text(
                                    text, maxLines = 1, fontWeight = FontWeight.Bold,
                                    fontSize = sp(min(d * 0.4f / 1.2f, d * 0.62f / max(1f, text.length * 0.6f)).coerceAtLeast(9f)),
                                    color = if (stale) c(0xFF9AA3AB) else if (x >= 0.9f) c(0xFFD92D20) else c(0xFF1B1F24),
                                )
                            }
                            Text(name, fontSize = sp(small), color = c(0xFF5B6670), maxLines = 1)
                        }
                    }
                }
                if (bottomLine.isNotEmpty()) Row(Modifier.padding(top = 6.dp)) {
                    if (tempText.isNotEmpty()) Text(
                        tempText, fontSize = sp(small * 1.1f), fontWeight = FontWeight.Bold,
                        color = if (celsius >= 80) c(0xFFD92D20) else if (celsius >= 70) c(0xFFB45309) else c(0xFF1B1F24),
                    )
                    if (tempText.isNotEmpty() && power.isNotEmpty()) Text("  ·  ", fontSize = sp(small * 1.1f), color = c(0xFF5B6670))
                    if (power.isNotEmpty()) Text(
                        if (power == "OK") "Power OK" else power, fontSize = sp(small * 1.1f),
                        fontWeight = if (power == "OK") FontWeight.Normal else FontWeight.Bold,
                        color = if (power == "OK") c(0xFF5B6670) else c(0xFFD92D20),
                    )
                }
            }
        }
    }
}

/**
 * A picture's file in the app's pictures folder: only a name the app keeps pictures under
 * ("3f9a0c1d2e4b5a69.jpg"), so a shared dashboard file can't name any other file.
 */
internal fun pictureFile(dir: String?, name: String): File? =
    if (dir.isNullOrEmpty() || !Regex("^[0-9a-f]{16}\\.[a-z]{3,4}$").matches(name)) null else File(dir, name)

/** A saved framing, [zoom, px, py], checked; else all of it, centered. */
internal fun frameOf(f: JSONArray?, zoom: Double = 0.0): Triple<Double, Double, Double> {
    if (f == null || f.length() != 3) return Triple(zoom, 0.5, 0.5)
    val a = (0 until 3).map { f.optDouble(it) }
    if (a.any { !it.isFinite() }) return Triple(zoom, 0.5, 0.5)
    return Triple(a[0].coerceIn(0.0, 5.0), a[1].coerceIn(0.0, 1.0), a[2].coerceIn(0.0, 1.0))
}

/** A picture loaded off the main thread, at most about `side` pixels across (memory). */
@Composable
private fun rememberPicture(file: File?, side: Int): ImageBitmap? {
    val bmp by produceState<ImageBitmap?>(null, file?.path, side) {
        value = if (file == null) null else withContext(Dispatchers.IO) {
            runCatching {
                val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(file.path, o)
                var sample = 1
                while (max(o.outWidth, o.outHeight) / (sample * 2) >= side) sample *= 2
                BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })?.asImageBitmap()
            }.getOrNull()
        }
    }
    return bmp
}

/**
 * A picture in a frame (the desktop's PictureFrame.qml): where it sits is three numbers, the
 * same on any screen of the same shape. `zoom` 1 fills the frame (cut to it); less shows more of
 * it, down to all of it (any number below that, e.g. 0); up to 5. `px`, `py`: the point of the
 * picture (0..1 across and down) at the frame's center, kept so it never leaves a gap it could
 * cover. `onMoved`: a drag moves it, a pinch zooms it about the fingers.
 */
@Composable
internal fun PictureFrame(
    file: File?, zoom: Double, px: Double, py: Double, modifier: Modifier = Modifier, onMoved: ((Double, Double, Double) -> Unit)? = null,
) {
    BoxWithConstraints(modifier) {
        val density = LocalDensity.current
        val fw = with(density) { maxWidth.toPx() }
        val fh = with(density) { maxHeight.toPx() }
        val bmp = rememberPicture(file, min(3000, max(256, (max(fw, fh) * 2).toInt())))
        if (bmp == null) return@BoxWithConstraints
        val iw = max(1, bmp.width).toDouble()
        val ih = max(1, bmp.height).toDouble()
        val cover = max(fw / iw, fh / ih)
        val minZoom = min(fw / iw, fh / ih) / cover
        fun clampZoom(v: Double) = (if (v.isFinite()) v else 1.0).coerceIn(minZoom, 5.0)
        // Bigger than the frame along this way: kept covering it; smaller: centered.
        fun clampAlong(v: Double, shown: Double, room: Double): Double {
            if (shown <= room + 0.5) return 0.5
            val m = room / 2 / shown
            return (if (v.isFinite()) v else 0.5).coerceIn(m, 1 - m)
        }
        val now by rememberUpdatedState(Triple(zoom, px, py))
        val sz = clampZoom(zoom)
        val dw = iw * cover * sz
        val dh = ih * cover * sz
        val cx = clampAlong(px, dw, fw.toDouble())
        val cy = clampAlong(py, dh, fh.toDouble())
        val gestures = if (onMoved == null) Modifier else Modifier.pointerInput(bmp, fw, fh) {
            detectTransformGestures { centroid, pan, zoomChange, _ ->
                val (z0, x0, y0) = now
                val s0 = clampZoom(z0)
                val w0 = iw * cover * s0
                val h0 = ih * cover * s0
                val c0x = clampAlong(x0, w0, fw.toDouble())
                val c0y = clampAlong(y0, h0, fh.toDouble())
                // The picture's point under the fingers stays under them.
                val ux = c0x + (centroid.x - fw / 2) / w0
                val uy = c0y + (centroid.y - fh / 2) / h0
                val nz = clampZoom(s0 * zoomChange)
                val nw = iw * cover * nz
                val nh = ih * cover * nz
                val nx = clampAlong(ux - (centroid.x - fw / 2) / nw - pan.x / nw, nw, fw.toDouble())
                val ny = clampAlong(uy - (centroid.y - fh / 2) / nh - pan.y / nh, nh, fh.toDouble())
                onMoved(nz, nx, ny)
            }
        }
        Canvas(Modifier.fillMaxSize().then(gestures)) {
            drawImage(
                bmp, dstOffset = IntOffset((fw / 2 - cx * dw).roundToInt(), (fh / 2 - cy * dh).roundToInt()),
                dstSize = IntSize(dw.roundToInt(), dh.roundToInt()),
            )
        }
    }
}

/** A Picture tile: the picture framed as set up, and a caption along the bottom if it has one. */
@Composable
internal fun PictureTile(t: JSONObject, picturesDir: String?, palette: String, h: Float) {
    val density = LocalDensity.current
    val file = pictureFile(picturesDir, t.optString("picture"))
    val (z, x, y) = frameOf(t.optJSONArray("frame"))
    Box(Modifier.fillMaxSize()) {
        if (file == null || !file.exists()) {
            Text(
                if (file == null) "No picture yet" else "The picture can't be shown", Modifier.align(Alignment.Center).padding(8.dp),
                fontSize = 14.sp, color = tcIn(0xFF8C96A0, palette), textAlign = TextAlign.Center,
            )
        } else PictureFrame(file, z, x, y, Modifier.fillMaxSize())
        val caption = t.optString("label")
        if (caption.isNotEmpty()) Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(tk(0x99000000)).padding(horizontal = 8.dp, vertical = 5.dp)) {
            Text(
                caption, Modifier.fillMaxWidth(), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center,
                fontSize = with(density) { (h * 0.08f).coerceIn(12f, 20f).dp.toSp() }, color = tk(0xFFFFFFFF),
            )
        }
    }
}

/** A text tile's setup: its message, alignment, size, box and heading. */
@Composable
internal fun TextSetupDialog(draft: TileDraft, onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    SetupPage("Text", onSave, onCancel) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            SheetLabel("Message")
            OutlinedTextField(
                draft.text, { onChange(draft.copy(text = it.take(500))) },
                Modifier.fillMaxWidth().heightIn(min = 110.dp).semantics { contentDescription = "Message" }, minLines = 3, shape = RoundedCornerShape(14.dp),
            )
        }
        AlignChoice("Align", draft.shape.ifEmpty { "center" }) { onChange(draft.copy(shape = it)) }
        // Its size: as large as fits, or one chosen (a heading over a group of tiles, notes).
        Column {
            WordChoices("Text size", listOf("fit" to "Best fit", "set" to "Choose"), if (draft.size > 0) "set" else "fit") {
                onChange(draft.copy(size = if (it == "set") (if (draft.size > 0) draft.size else 28) else 0))
            }
            if (draft.size > 0) SheetSlider("Size", draft.size, 12, 120, 4) { onChange(draft.copy(size = it)) }
        }
        // Without a box: a heading or title straight on the dashboard.
        SheetSwitch("Box", "Off: the words are on the dashboard itself, with no border or background.", draft.box) { onChange(draft.copy(box = it)) }
        SheetField("Heading (optional)", draft.label, "", 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/**
 * A picture tile's setup: the picture, chosen on this device and kept in the app's pictures
 * folder (the core copies it, pictures.rs), framed by hand in a frame the tile's shape (`aspect`,
 * width over height), and an optional caption.
 */
@Composable
internal fun PictureSetupDialog(
    draft: TileDraft, aspect: Float, picturesDir: String?, added: JSONObject?, send: (JSONObject) -> Unit,
    onChange: (TileDraft) -> Unit, onSave: () -> Unit, onCancel: () -> Unit,
) {
    val current by rememberUpdatedState(draft)
    // A fresh picture is framed anew: all of it.
    val chooser = rememberPictureChooser(send, added) { name -> onChange(current.copy(picture = name, frame = null)) }
    SetupPage("Picture", onSave, onCancel) {
        val file = pictureFile(picturesDir, draft.picture)
        if (file != null) {
            val (z, x, y) = draft.frame ?: Triple(0.0, 0.5, 0.5)
            PictureBox(aspect) { m ->
                PictureFrame(file, z, x, y, m) { nz, nx, ny -> onChange(current.copy(frame = Triple(nz, nx, ny))) }
            }
            SheetNote("Drag to move it. Pinch to zoom.")
        }
        chooser.Status()
        DrawerButton(if (draft.picture.isNotEmpty()) "Change" else "Choose a picture", ButtonLook.Tonal, chooser.launch, Modifier.fillMaxWidth(), fill = true)
        SheetField("Caption (optional)", draft.label, "", 40, onSave) { onChange(draft.copy(label = it)) }
    }
}

/**
 * Choosing a picture on this device: `launch` opens Android's picker; the picture is copied
 * where the core can read it, the core copies it into the pictures folder (checking it), and
 * `onAdded` gets the name it's kept under. `Status()` says while it's being added, or why not.
 */
internal class PictureChooser(val launch: () -> Unit, private val waiting: () -> Boolean, private val failed: () -> Boolean) {
    @Composable
    fun Status() {
        if (waiting()) Text("Adding the picture…", fontSize = 15.sp, color = Soft)
        if (failed()) Text("That picture couldn't be added. Pictures can be PNG or JPEG, up to 25 MB.", fontSize = 15.sp, color = tk(0xFFB42318))
    }
}

@Composable
internal fun rememberPictureChooser(send: (JSONObject) -> Unit, added: JSONObject?, onAdded: (String) -> Unit): PictureChooser {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    // The file being added: the core's picture_added names it when it's copied in.
    var waitingFor by remember { mutableStateOf<String?>(null) }
    var failed by remember { mutableStateOf(false) }
    val done by rememberUpdatedState(onAdded)
    LaunchedEffect(added?.toString(), waitingFor) {
        val w = waitingFor ?: return@LaunchedEffect
        if (added != null && added.optString("from") == w) {
            waitingFor = null
            done(added.optString("name"))
        }
    }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.GetContent()) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        scope.launch {
            val path = withContext(Dispatchers.IO) { runCatching { copyPicture(context, uri) }.getOrNull() }
            if (path == null) { failed = true; return@launch }
            failed = false
            waitingFor = path
            send(JSONObject().put("cmd", "picture_add").put("path", path))
        }
    }
    return PictureChooser({ picker.launch("image/*") }, { waitingFor != null }, { failed })
}

/**
 * A picture chosen on this device, copied where the core can read it (it copies it on into the
 * pictures folder, checking it).
 */
private fun copyPicture(context: Context, uri: Uri): String {
    val dir = File(context.cacheDir, "picture").apply { mkdirs() }
    dir.listFiles()?.forEach { it.delete() }
    val type = context.contentResolver.getType(uri) ?: ""
    val file = File(dir, "chosen-${System.currentTimeMillis()}." + if (type.contains("png")) "png" else "jpg")
    context.contentResolver.openInputStream(uri)?.use { input -> file.outputStream().use { input.copyTo(it) } }
    return file.absolutePath
}
