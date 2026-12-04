/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.capture

import org.desklink.mobile.ui.compose.screenTopPadding
import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.ui.semantics.heading
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.PrimaryButton
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.tokens
import kotlin.math.hypot

/*
 * The pieces of the Insert-from-phone screen that draw something, apart from the activity (which owns the camera, the
 * permission and what is sent) so a test or a shot can show every state without a camera.
 */

private val PictureShape = RoundedCornerShape(16.dp)
private val ChipShape = RoundedCornerShape(12.dp)

/**
 * The whole screen: the header, the title and what happens to the result, the picture or text, and the bottom row.
 * imePadding: editing the recognised text must not hide Send under the keyboard.
 */
@Composable
fun CaptureFrame(onBack: () -> Unit, title: String, subtitle: String, actions: @Composable () -> Unit, content: @Composable BoxScope.() -> Unit) {
    // A short screen (a phone on its side, split screen): the picture takes the left, tall as the screen; the title, what happens
    // to the result and the buttons stack in a column on the right. Stacked above it the picture was squeezed to a strip.
    // A tablet (or any wide window) gets the same split: the picture centred, a 360 dp panel beside it, not a phone column stretched.
    val config = LocalConfiguration.current
    val short = config.screenHeightDp < SHORT_BELOW_DP || config.screenWidthDp >= 720
    val panel = if (config.screenWidthDp >= 720) 360.dp else 300.dp
    val big = LocalDensity.current.fontScale >= 1.5f
    val titleBlock: @Composable () -> Unit = {
        // Never cut: the computer's name and what it wants read whole, at any text size.
        Text(
            title,
            fontSize = if (big) 22.sp else 28.sp, lineHeight = if (big) 28.sp else 34.sp, fontWeight = FontWeight.Medium,
            color = tokens.text,
            modifier = Modifier.padding(start = 20.dp, end = 12.dp, bottom = 4.dp).semantics { heading() },
        )
        Text(subtitle, style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = tokens.textDim, modifier = Modifier.padding(start = 20.dp, end = 12.dp, bottom = 14.dp))
    }
    if (short) {
        Row(Modifier.fillMaxSize().background(tokens.bg).screenTopPadding().navigationBarsPadding().imePadding()) {
            Box(Modifier.weight(1f).fillMaxSize().padding(start = 16.dp, top = 8.dp, bottom = 8.dp, end = if (config.screenWidthDp >= 720) 16.dp else 0.dp), content = content)
            Column(Modifier.width(panel).fillMaxHeight().verticalScroll(rememberScrollState())) {
                ScreenHeader(onBack = onBack)
                titleBlock()
                Spacer(Modifier.weight(1f))
                actions()
            }
        }
    } else {
        Column(Modifier.fillMaxSize().background(tokens.bg).screenTopPadding().navigationBarsPadding().imePadding()) {
            ScreenHeader(onBack = onBack)
            titleBlock()
            Box(Modifier.weight(1f).fillMaxWidth().padding(horizontal = 16.dp), content = content)
            actions()
        }
    }
}

private const val SHORT_BELOW_DP = 500

/** A button of the bottom row: its words and what it does. */
class CaptureAction(val label: String, val onClick: () -> Unit)

/** The photo or the flattened page, whole inside its frame. */
@Composable
fun CapturePicture(bitmap: Bitmap, description: String, modifier: Modifier = Modifier) {
    Image(
        bitmap.asImageBitmap(),
        contentDescription = description,
        contentScale = ContentScale.Fit,
        modifier = modifier.fillMaxSize().clip(PictureShape).background(tokens.fill),
    )
}

/**
 * The photo with the page's four corners: drag a handle to where the page's corner is. The matte behind the photo is black
 * (a picture's own backdrop, not a theme colour); the outline and handles use the accent. A handle is grabbed from three
 * handle widths away, so a thumb that lands near it still moves it.
 */
@Composable
fun CropOverlay(bitmap: Bitmap, corners: Quad, onCorners: (Quad) -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val handle = with(LocalDensity.current) { 24.dp.toPx() }
    val description = stringResource(R.string.capture_corners_description)
    val labels = CornerLabels(
        move = stringResource(R.string.capture_corner_move, "%1\$s", "%2\$s"),
        corners = listOf(R.string.capture_corner_top_left, R.string.capture_corner_top_right, R.string.capture_corner_bottom_right, R.string.capture_corner_bottom_left).map { stringResource(it) },
        dirs = listOf(R.string.capture_dir_left, R.string.capture_dir_right, R.string.capture_dir_up, R.string.capture_dir_down).map { stringResource(it) },
    )
    BoxWithConstraints(modifier.fillMaxSize().clip(PictureShape).background(Color.Black)) {
        val w = constraints.maxWidth.toFloat(); val h = constraints.maxHeight.toFloat()
        // A handle's width of margin, so a corner at the photo's edge stays whole and grabbable.
        val scale = minOf((w - 2 * handle) / bitmap.width, (h - 2 * handle) / bitmap.height)
        val ox = (w - bitmap.width * scale) / 2; val oy = (h - bitmap.height * scale) / 2
        fun toView(p: Pair<Float, Float>) = Offset(ox + p.first * scale, oy + p.second * scale)
        val image = remember(bitmap) { bitmap.asImageBitmap() }
        var dragging by remember { mutableStateOf(-1) }
        // The latest corners, read inside the gesture without restarting it on every move.
        val current by androidx.compose.runtime.rememberUpdatedState(corners)
        Canvas(
            Modifier
                .fillMaxSize()
                .semantics {
                    contentDescription = description
                    // A screen reader has no drag: each corner can be nudged a step (2 % of the photo) any way.
                    customActions = cornerActions(labels, bitmap.width, bitmap.height, { current }, onCorners)
                }
                .pointerInput(bitmap) {
                    detectDragGestures(
                        onDragStart = { at ->
                            val points = current.points.map(::toView)
                            dragging = points.indices.minByOrNull { hypot(points[it].x - at.x, points[it].y - at.y) }
                                ?.takeIf { hypot(points[it].x - at.x, points[it].y - at.y) < handle * 3 } ?: -1
                        },
                        onDragEnd = { dragging = -1 },
                        onDragCancel = { dragging = -1 },
                    ) { change, delta ->
                        val index = dragging
                        if (index < 0) return@detectDragGestures
                        change.consume()
                        val (x, y) = current.points[index]
                        val moved = (x + delta.x / scale).coerceIn(0f, bitmap.width.toFloat()) to (y + delta.y / scale).coerceIn(0f, bitmap.height.toFloat())
                        onCorners(Quad(current.points.toMutableList().also { it[index] = moved }))
                    }
                },
        ) {
            drawImage(image, dstOffset = IntOffset(ox.toInt(), oy.toInt()), dstSize = IntSize((bitmap.width * scale).toInt(), (bitmap.height * scale).toInt()))
            val points = corners.points.map(::toView)
            val outline = Path().apply {
                moveTo(points[0].x, points[0].y)
                points.drop(1).forEach { lineTo(it.x, it.y) }
                close()
            }
            drawPath(outline, t.accent.copy(alpha = 0.18f))
            drawPath(outline, t.accent, style = Stroke(width = 2.dp.toPx()))
            points.forEachIndexed { i, p ->
                val r = if (i == dragging) handle * 0.9f else handle * 0.6f
                // White fill, a dark outer edge and the accent ring: clear on a dark photo (white) and on a light one (the edge), 3:1 either way.
                drawCircle(Color.Black.copy(alpha = 0.55f), radius = r + 1.5.dp.toPx(), center = p)
                drawCircle(Color.White, radius = r, center = p)
                drawCircle(t.accent, radius = r, center = p, style = Stroke(width = 3.dp.toPx()))
            }
        }
    }
}

/** The words of the sixteen corner actions: "Move top left corner left". */
class CornerLabels(val move: String, val corners: List<String>, val dirs: List<String>)

/** One step of a corner nudge, as a share of the photo's side. */
internal const val CORNER_STEP = 0.02f

/** [quad] with corner [index] moved one step [dx], [dy] (-1, 0 or 1 each), kept inside the photo. */
internal fun nudged(quad: Quad, index: Int, dx: Int, dy: Int, width: Int, height: Int): Quad {
    val (x, y) = quad.points[index]
    val moved = (x + dx * CORNER_STEP * width).coerceIn(0f, width.toFloat()) to (y + dy * CORNER_STEP * height).coerceIn(0f, height.toFloat())
    return Quad(quad.points.toMutableList().also { it[index] = moved })
}

internal fun cornerActions(labels: CornerLabels, width: Int, height: Int, current: () -> Quad, onCorners: (Quad) -> Unit): List<androidx.compose.ui.semantics.CustomAccessibilityAction> {
    val steps = listOf(-1 to 0, 1 to 0, 0 to -1, 0 to 1)
    return labels.corners.flatMapIndexed { corner, name ->
        steps.mapIndexed { d, (dx, dy) ->
            androidx.compose.ui.semantics.CustomAccessibilityAction(labels.move.replace("%1\$s", name).replace("%2\$s", labels.dirs[d])) {
                onCorners(nudged(current(), corner, dx, dy, width, height)); true
            }
        }
    }
}

/** Colour, Greyscale, Black & white: one choice of three, each 48 dp tall, wrapping rather than clipping at large text. */
@Composable
fun FilterBar(filter: ScanFilter, onFilter: (ScanFilter) -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
    androidx.compose.foundation.layout.FlowRow(
        modifier.fillMaxWidth().selectableGroup(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        listOf(ScanFilter.COLOUR to R.string.capture_filter_colour, ScanFilter.GREY to R.string.capture_filter_grey, ScanFilter.BLACK_WHITE to R.string.capture_filter_bw)
            .forEach { (value, label) ->
                val selected = filter == value
                Box(
                    Modifier.heightIn(min = 48.dp).selectable(selected = selected, role = Role.RadioButton) { onFilter(value) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        stringResource(label),
                        style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary,
                        fontWeight = FontWeight.Medium,
                        color = if (selected) t.onAccentContainer else t.text,
                        modifier = Modifier
                            .background(if (selected) t.accentContainer else Color.Transparent, ChipShape)
                            .border(1.dp, if (selected) t.accentContainer else t.hairlineStrong, ChipShape)
                            .padding(horizontal = 16.dp, vertical = 9.dp),
                    )
                }
            }
    }
}

/** The pages already scanned, small, in the order they will be sent. */
@Composable
fun PageStrip(pages: List<Bitmap>, modifier: Modifier = Modifier) {
    val t = tokens
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        pages.forEachIndexed { i, p ->
            Image(
                p.asImageBitmap(),
                contentDescription = stringResource(R.string.capture_page_description, i + 1),
                contentScale = ContentScale.Crop,
                modifier = Modifier.size(48.dp, 64.dp).clip(RoundedCornerShape(8.dp)).border(1.dp, t.hairline, RoundedCornerShape(8.dp)),
            )
        }
    }
}

/** The recognised text, editable, under the line that tells the person to check it before it goes. */
@Composable
fun TextCheck(text: String, onText: (String) -> Unit, busy: Boolean, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(stringResource(R.string.capture_text_hint), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = tokens.textDim)
        DeskTextField(
            value = text,
            onValueChange = onText,
            modifier = Modifier.fillMaxWidth().weight(1f),
            placeholder = if (!busy) stringResource(R.string.capture_text_none) else null,
            name = stringResource(R.string.capture_text_hint),
        )
    }
}

/** A Wi-Fi code's password field, hidden: "WIFI:S:Home;T:WPA;P:secret;;" shows as "WIFI:S:Home;T:WPA;P:••••••;;". Only what is shown; what is sent stays whole. */
fun maskedWifi(code: String): String = Regex("""(?<=[:;])P:[^;]*""").replace(code, "P:••••••")

private fun hasWifiPassword(code: String) = code.startsWith("WIFI:", ignoreCase = true) && Regex("""(?<=[:;])P:[^;]+""").containsMatchIn(code)

/**
 * What a QR code said, in mono, under what kind of code it is (a Wi-Fi code says the computer can join it). A Wi-Fi code's
 * password is hidden until the person chooses Show; the code that is sent is the whole one either way.
 */
@Composable
fun QrResultCard(text: String, modifier: Modifier = Modifier) {
    val t = tokens
    val wifi = text.startsWith("WIFI:", ignoreCase = true)
    var shown by remember(text) { mutableStateOf(false) }
    val secret = hasWifiPassword(text)
    Column(
        modifier.fillMaxWidth().background(t.surface, PictureShape).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Text(stringResource(if (wifi) R.string.capture_qr_wifi else R.string.capture_qr_read), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim)
        Text(if (secret && !shown) maskedWifi(text) else text, style = org.desklink.mobile.ui.compose.DeskLinkType.lede, fontFamily = MonoFamily, maxLines = 8)
        if (secret) org.desklink.mobile.ui.compose.DeskTextButton(stringResource(if (shown) R.string.session_password_hide else R.string.session_password_show), { shown = !shown })
    }
}

/** At and above this font scale the two buttons stack (the primary on top) instead of sharing a row, so neither label clips. */
internal const val STACK_ACTIONS_AT = 1.3f

/** The bottom row: the quiet choice on the left, the primary on the right; stacked, the primary first, at large text. */
@Composable
fun CaptureActions(secondary: CaptureAction?, primary: CaptureAction?, enabled: Boolean, primaryEnabled: Boolean = true, modifier: Modifier = Modifier) {
    // Stacked only where the room is narrow: given a wide row the two still fit side by side at large text.
    BoxWithConstraints(modifier) {
    val stacked = LocalDensity.current.fontScale >= STACK_ACTIONS_AT && maxWidth < 420.dp
    if (stacked) {
        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            primary?.let { PrimaryButton(it.label, it.onClick, Modifier.fillMaxWidth(), height = 56.dp, enabled = enabled && primaryEnabled) }
            secondary?.let { SecondaryButton(it.label, it.onClick, Modifier.fillMaxWidth(), height = 56.dp, enabled = enabled) }
        }
    } else {
        Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            secondary?.let { SecondaryButton(it.label, it.onClick, Modifier.weight(1f), enabled = enabled) }
            primary?.let { PrimaryButton(it.label, it.onClick, Modifier.weight(1f), enabled = enabled && primaryEnabled) }
        }
    }
    }
}
