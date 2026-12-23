/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.platform.LocalFocusManager
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.AccentChoice
import org.desklink.mobile.ui.compose.DarkTokens
import org.desklink.mobile.ui.compose.DeskLinkColors
import org.desklink.mobile.ui.compose.DeskLinkPaletteTheme
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.LightTokens
import org.desklink.mobile.ui.compose.accentFromHsv
import org.desklink.mobile.ui.compose.ACCENT_PALETTE
import org.desklink.mobile.ui.compose.accentHex
import org.desklink.mobile.ui.compose.accentToHsv
import org.desklink.mobile.ui.compose.components.DeskBottomSheet
import org.desklink.mobile.ui.compose.components.PillButton
import org.desklink.mobile.ui.compose.components.PillKind
import org.desklink.mobile.ui.compose.deriveAccent
import org.desklink.mobile.ui.compose.hueStripBrush
import org.desklink.mobile.ui.compose.parseAccentHex
import org.desklink.mobile.ui.compose.satBrush
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.valueBrush
import org.desklink.mobile.ui.compose.withAccent
import kotlin.math.roundToInt

@Composable
internal fun AccentChoice.name(): String = preset?.let { stringResource(it.label()) } ?: stringResource(R.string.accent_custom)

/** A small card drawn with [colors] (a whole token set): the app's ground, a heading, a link, a button, a switch and a chip. */
@Composable
internal fun AccentPreview(colors: DeskLinkColors, themeName: String, modifier: Modifier = Modifier) {
    val description = stringResource(R.string.accent_preview_description, themeName)
    DeskLinkPaletteTheme(colors) {
        val t = tokens
        Column(
            modifier.clearAndSetSemantics { contentDescription = description }
                .clip(DeskLinkShape.card).background(t.bg).border(1.dp, t.hairline, DeskLinkShape.card).padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(stringResource(R.string.accent_preview_app), style = DeskLinkType.rowTitle, color = t.text)
            Text(stringResource(R.string.accent_preview_link), style = DeskLinkType.rowSummary, color = t.accentText)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(width = 44.dp, height = 26.dp).clip(CircleShape).background(t.accent), contentAlignment = Alignment.CenterEnd) {
                    Box(Modifier.padding(3.dp).size(20.dp).background(t.onAccent, CircleShape))
                }
                Text(
                    stringResource(R.string.accent_preview_chip), style = DeskLinkType.label, color = t.onAccentContainer,
                    modifier = Modifier.clip(CircleShape).background(t.accentContainer).padding(horizontal = 12.dp, vertical = 5.dp),
                )
            }
            PillButton(stringResource(R.string.accent_preview_button), onClick = {}, Modifier.fillMaxWidth())
        }
    }
}

/** The bottom sheet that picks any colour: a saturation/brightness square, a hue strip and a hex field, with the result shown in both themes. */
@Composable
internal fun AccentPickerSheet(initial: Int, onApply: (Int) -> Unit, onDismiss: () -> Unit) =
    DeskBottomSheet(onDismiss) { AccentPickerContent(initial, onApply, onDismiss) }

/** The sheet's body (also drawn on its own by the screenshot tests: a modal window is not part of the page's tree). */
@Composable
internal fun AccentPickerContent(initial: Int, onApply: (Int) -> Unit, onDismiss: () -> Unit) {
    val start = remember { accentToHsv(initial) }
    // The hue is kept apart from the colour: a grey or black has no hue of its own, and dragging the square must not reset the strip.
    var hue by androidx.compose.runtime.saveable.rememberSaveable { mutableFloatStateOf(start[0]) }
    var sat by androidx.compose.runtime.saveable.rememberSaveable { mutableFloatStateOf(start[1]) }
    var value by androidx.compose.runtime.saveable.rememberSaveable { mutableFloatStateOf(start[2]) }
    var hex by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(accentHex(initial)) }
    val color = accentFromHsv(hue, sat, value)
    val palette = remember(color) { deriveAccent(color) }
    fun edited() { hex = accentHex(accentFromHsv(hue, sat, value)) }
    val parsed = parseAccentHex(hex)

    run {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(stringResource(R.string.accent_picker_title), style = DeskLinkType.rowTitle, color = tokens.text)
            Text(stringResource(R.string.accent_picker_hint), style = DeskLinkType.rowSummary, color = tokens.textDim)
            AccentSwatches(hex) { c ->
                accentToHsv(c).let { h -> hue = h[0]; sat = h[1]; value = h[2] }
                hex = accentHex(c)
            }
            val dark = stringResource(R.string.accent_preview_dark)
            val light = stringResource(R.string.accent_preview_light)
            // Side by side, one under the other when the text is very large.
            if (LocalDensity.current.fontScale > 1.3f) {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    AccentPreview(DarkTokens.withAccent(palette), dark, Modifier.fillMaxWidth())
                    AccentPreview(LightTokens.withAccent(palette), light, Modifier.fillMaxWidth())
                }
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    AccentPreview(DarkTokens.withAccent(palette), dark, Modifier.weight(1f))
                    AccentPreview(LightTokens.withAccent(palette), light, Modifier.weight(1f))
                }
            }
            SaturationValueSquare(hue, sat, value) { s, v -> sat = s; value = v; edited() }
            HueStrip(hue) { hue = it; edited() }
            val focus = LocalFocusManager.current
            OutlinedTextField(
                value = hex,
                onValueChange = { text ->
                    hex = text.take(7)
                    parseAccentHex(hex)?.let { c -> accentToHsv(c).let { h -> if (h[1] > 0f && h[2] > 0f) hue = h[0]; sat = h[1]; value = h[2] } }
                },
                label = { Text(stringResource(R.string.accent_picker_hex)) },
                isError = parsed == null,
                supportingText = if (parsed == null) ({ Text(stringResource(R.string.accent_picker_hex_error)) }) else null,
                singleLine = true,
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters, keyboardType = KeyboardType.Ascii, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { focus.clearFocus() }),
                modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                PillButton(stringResource(R.string.accent_picker_cancel), onDismiss, Modifier.weight(1f), kind = PillKind.GLASS)
                PillButton(stringResource(R.string.accent_picker_apply), { if (parsed != null) onApply(parsed) }, Modifier.weight(1f), enabled = parsed != null)
            }
        }
    }
}

/** The ready-made colours ([ACCENT_PALETTE]): families across, shades down; the one matching [hex] shows a ring. */
@Composable
private fun AccentSwatches(hex: String, onPick: (Int) -> Unit) {
    val families = listOf(
        R.string.accent_family_blue, R.string.accent_family_green, R.string.accent_family_yellow, R.string.accent_family_orange,
        R.string.accent_family_red, R.string.accent_family_purple, R.string.accent_family_brown,
    ).map { stringResource(it) }
    val label = stringResource(R.string.accent_palette_label)
    Column(Modifier.fillMaxWidth().semantics { contentDescription = label }, verticalArrangement = Arrangement.spacedBy(2.dp)) {
        ACCENT_PALETTE.forEachIndexed { shade, row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                row.forEachIndexed { family, argb ->
                    val on = accentHex(argb).equals(hex, ignoreCase = true)
                    val name = stringResource(R.string.accent_swatch, families[family], shade + 1)
                    // A 48 dp target around a 34 dp disc; the chosen one has a ring in the text colour.
                    Box(
                        Modifier.size(48.dp).clip(CircleShape).selectable(selected = on, role = Role.RadioButton, onClick = { onPick(argb) })
                            .semantics { contentDescription = name },
                        contentAlignment = Alignment.Center,
                    ) {
                        Box(
                            Modifier.size(34.dp).clip(CircleShape).background(Color(argb))
                                .then(if (on) Modifier.border(3.dp, tokens.text, CircleShape) else Modifier.border(1.dp, tokens.hairline, CircleShape)),
                        )
                    }
                }
            }
        }
    }
}

private const val STEP = 0.02f

/** x across is saturation, y down is brightness (1 at the top). Touch, drag, arrow keys and four TalkBack actions all move it. */
@Composable
private fun SaturationValueSquare(hue: Float, sat: Float, value: Float, onChange: (Float, Float) -> Unit) {
    var size by remember { mutableStateOf(IntSize.Zero) }
    val name = stringResource(R.string.accent_picker_square)
    val state = stringResource(R.string.accent_picker_square_state, (sat * 100).roundToInt(), (value * 100).roundToInt())
    val moreSat = stringResource(R.string.accent_picker_more_sat); val lessSat = stringResource(R.string.accent_picker_less_sat)
    val brighter = stringResource(R.string.accent_picker_brighter); val darker = stringResource(R.string.accent_picker_darker)
    val latest = androidx.compose.runtime.rememberUpdatedState(Triple(sat, value, onChange)).value
    fun at(p: Offset) { if (size.width > 0 && size.height > 0) latest.third((p.x / size.width).coerceIn(0f, 1f), 1f - (p.y / size.height).coerceIn(0f, 1f)) }
    fun nudge(ds: Float, dv: Float) = latest.third((latest.first + ds).coerceIn(0f, 1f), (latest.second + dv).coerceIn(0f, 1f))
    val ring = tokens.text
    Box(
        Modifier.fillMaxWidth().height(200.dp).clip(RoundedCornerShape(16.dp)).onSizeChanged { size = it }
            .pointerInput(Unit) { detectTapGestures { at(it) } }
            .pointerInput(Unit) { detectDragGestures(onDragStart = { at(it) }) { change, _ -> at(change.position) } }
            .semantics {
                contentDescription = name; stateDescription = state
                customActions = listOf(
                    CustomAccessibilityAction(moreSat) { nudge(0.1f, 0f); true }, CustomAccessibilityAction(lessSat) { nudge(-0.1f, 0f); true },
                    CustomAccessibilityAction(brighter) { nudge(0f, 0.1f); true }, CustomAccessibilityAction(darker) { nudge(0f, -0.1f); true },
                )
            }
            .onPreviewKeyEvent {
                if (it.type != KeyEventType.KeyDown) false else when (it.key) {
                    Key.DirectionLeft -> { nudge(-STEP, 0f); true }
                    Key.DirectionRight -> { nudge(STEP, 0f); true }
                    Key.DirectionUp -> { nudge(0f, STEP); true }
                    Key.DirectionDown -> { nudge(0f, -STEP); true }
                    else -> false
                }
            }
            .focusable(),
    ) {
        Canvas(Modifier.fillMaxWidth().height(200.dp)) {
            drawRect(satBrush(hue)); drawRect(valueBrush())
            val r = 12.dp.toPx()
            val c = Offset((sat * this.size.width).coerceIn(r, this.size.width - r), ((1f - value) * this.size.height).coerceIn(r, this.size.height - r))
            drawCircle(Color.Black, 12.dp.toPx(), c, style = androidx.compose.ui.graphics.drawscope.Stroke(5.dp.toPx()))
            drawCircle(ring, 11.dp.toPx(), c, style = androidx.compose.ui.graphics.drawscope.Stroke(3.dp.toPx()))
        }
    }
}

/** The hue, 0..360, across a 48 dp touch row; also a slider for TalkBack (set progress) and the arrow keys. */
@Composable
private fun HueStrip(hue: Float, onChange: (Float) -> Unit) {
    var width by remember { mutableStateOf(0) }
    val name = stringResource(R.string.accent_picker_hue)
    val state = stringResource(R.string.accent_picker_hue_state, hue.roundToInt())
    val latest = androidx.compose.runtime.rememberUpdatedState(hue to onChange).value
    fun at(x: Float) { if (width > 0) latest.second((x / width).coerceIn(0f, 1f) * 360f) }
    fun nudge(d: Float) = latest.second((latest.first + d).coerceIn(0f, 360f))
    val thumb = 28.dp
    val density = LocalDensity.current
    Box(
        Modifier.fillMaxWidth().height(48.dp).onSizeChanged { width = it.width }
            .pointerInput(Unit) { detectTapGestures { at(it.x) } }
            .pointerInput(Unit) { detectDragGestures(onDragStart = { at(it.x) }) { change, _ -> at(change.position.x) } }
            .semantics {
                contentDescription = name; stateDescription = state
                setProgress { v -> latest.second(v.coerceIn(0f, 360f)); true }
            }
            .onPreviewKeyEvent {
                if (it.type != KeyEventType.KeyDown) false else when (it.key) {
                    Key.DirectionLeft, Key.DirectionDown -> { nudge(-6f); true }
                    Key.DirectionRight, Key.DirectionUp -> { nudge(6f); true }
                    else -> false
                }
            }
            .focusable(),
        contentAlignment = Alignment.CenterStart,
    ) {
        Canvas(Modifier.fillMaxWidth().height(20.dp).clip(CircleShape)) { drawRect(hueStripBrush(), size = Size(size.width, size.height)) }
        val x = with(density) { (hue / 360f * (width - thumb.toPx())).toDp() }
        Box(
            Modifier.padding(start = x.coerceAtLeast(0.dp)).size(thumb).border(3.dp, tokens.text, CircleShape)
                .padding(3.dp).background(Color.hsv(hue.coerceIn(0f, 359.9f), 1f, 1f), CircleShape),
        )
    }
}
