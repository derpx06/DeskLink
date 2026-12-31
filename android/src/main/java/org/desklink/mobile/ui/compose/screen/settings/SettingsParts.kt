/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.settings

import org.desklink.mobile.ui.compose.cardEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import org.desklink.mobile.ui.compose.HueTint
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.semantics.heading
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Alignment
import androidx.compose.ui.draw.clip
import org.desklink.mobile.ui.compose.pressScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.desksettings.AskBook
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskDialog
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.askWords
import org.desklink.mobile.ui.compose.tokens

/** Whether [desk] can be asked to turn [key] on right now (it reports it off). Reads the live report, so the row appears and goes with it. */
@Composable
internal fun deskAskable(desk: DeskSettings, key: String): Boolean {
    val plugin = desk.asker ?: return false
    @Suppress("UNUSED_VARIABLE") val changed = plugin.asksChanged
    @Suppress("UNUSED_VARIABLE") val peers by org.desklink.mobile.plugins.permissions.PeerPermissions.all.collectAsState()
    return plugin.askable(key)
}

/**
 * One row for a setting that is off at the computer: its title, one line saying where it stands ("Off on X", "X said not now"), and a
 * single "Ask" button. Replaces a dimmed switch row followed by a separate "Off on X / Ask on computer" row.
 */
@Composable
internal fun AskRow(desk: DeskSettings, key: String, title: String, icon: Int?, offLine: String) {
    val plugin = desk.asker ?: return
    val state = plugin.askState(key)
    val waiting = state == AskBook.State.WAITING || state == AskBook.State.BLOCKED
    GroupRow(
        title, icon = icon,
        subtitle = if (state == null) offLine else askWords(state, desk.name),
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
    ) {
        if (!waiting) SecondaryButton(
            stringResource(if (state == null) R.string.ask_short else R.string.ask_again),
            { plugin.askDesk(key) }, tonal = true, height = 48.dp, modifier = Modifier.padding(start = 4.dp),
        )
    }
}

/** A security code as lines of eight bytes joined by colons: no line is ever broken inside a byte, and there is no trailing colon. */
internal fun groupedCode(code: String): String = code.trim().trimEnd(':').split(':').chunked(8).joinToString("\n") { it.joinToString(":") }

/** "Encryption": both security codes whole and selectable, then the connection version. */
@Composable
internal fun EncryptionInfoDialog(mine: String, theirs: String, version: String, onClose: () -> Unit) {
    val t = tokens
    @Composable fun code(label: String, value: String) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            androidx.compose.material3.Text(label, style = DeskLinkType.rowSummary, color = t.textDim)
            androidx.compose.material3.Text(groupedCode(value), style = TextStyle(fontFamily = MonoFamily, fontSize = 14.sp, lineHeight = 20.sp), color = t.text)
        }
    }
    DeskDialog(
        onDismissRequest = onClose,
        title = stringResource(R.string.device_encryption),
        text = {
            SelectionContainer {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    code(stringResource(R.string.my_device_fingerprint).trimEnd(':'), mine)
                    code(stringResource(R.string.remote_device_fingerprint).trimEnd(':'), theirs)
                    androidx.compose.material3.Text(stringResource(R.string.protocol_version).trimEnd(':') + " " + version, style = DeskLinkType.rowSummary, color = t.textDim)
                }
            }
        },
        confirm = DialogAction(stringResource(R.string.ok)) { onClose() },
    )
}

// ---- grouped list pieces (local until the shared tokens and rows land) ---------------------------------------------------------

/** Rows on one surface: 24 dp corners, a 1 dp hairline outline; the caller puts an [InsetDivider] between rows. */
@Composable
internal fun GroupCard(modifier: Modifier = Modifier, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
    val t = tokens
    val shape = androidx.compose.foundation.shape.RoundedCornerShape(24.dp)
    Column(
        modifier.fillMaxWidth().clip(shape).background(t.surface, shape).cardEdge(shape),
        content = content,
    )
}

/** A 1 dp hairline starting [start] in (under the icon tile, so the line aligns with the words). */
@Composable
internal fun InsetDivider(start: androidx.compose.ui.unit.Dp = 68.dp) {
    Box(Modifier.fillMaxWidth().padding(start = start, end = 0.dp).height(1.dp).background(tokens.hairline))
}

/** A rounded tile with one glyph: neutral, in its page's own [hue], or in the accent when [done]. 38 dp, 11 dp corners (40 / 13 when [size] is 40). */
@Composable
internal fun SettingsTile(@androidx.annotation.DrawableRes icon: Int, done: Boolean = false, size: androidx.compose.ui.unit.Dp = 38.dp, hue: androidx.compose.ui.graphics.Color? = null) {
    val t = tokens
    val tint = hue?.let { t.hueTint(it) } ?: if (done) HueTint(t.accentText, t.accentContainer) else HueTint(t.text, t.surface2)
    Box(
        Modifier.size(size).clip(androidx.compose.foundation.shape.RoundedCornerShape(if (size >= 40.dp) 13.dp else 11.dp))
            .background(tint.tile),
        contentAlignment = Alignment.Center,
    ) {
        androidx.compose.material3.Icon(androidx.compose.ui.res.painterResource(icon), contentDescription = null, tint = tint.glyph, modifier = Modifier.size(20.dp))
    }
}

/** The one "Needs your OK" mark: a small accent chip. */
@Composable
internal fun NeedsChip() {
    val t = tokens
    androidx.compose.material3.Text(
        stringResource(R.string.settings_needs_ok),
        style = DeskLinkType.metaSmall.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold),
        // Solid: on the row's own accent wash a tonal chip could not be seen.
        color = t.onAccent,
        modifier = Modifier.clip(androidx.compose.foundation.shape.RoundedCornerShape(12.dp)).background(t.accent).padding(horizontal = 10.dp, vertical = 4.dp),
    )
}

/** A progress ring with "done/total" inside. */
@Composable
internal fun SetupRing(done: Int, total: Int, modifier: Modifier = Modifier) {
    val t = tokens
    val track = t.hairlineStrong
    val accent = t.accent
    val label = "$done/$total"
    val frac by androidx.compose.animation.core.animateFloatAsState(if (total > 0) done.toFloat() / total else 0f, androidx.compose.animation.core.tween(if (org.desklink.mobile.ui.compose.LocalReducedMotion.current) 0 else org.desklink.mobile.ui.compose.DeskLinkMotion.SLOW), label = "setup-ring")
    Box(modifier.size(64.dp).semantics { contentDescription = label }, contentAlignment = Alignment.Center) {
        androidx.compose.foundation.Canvas(Modifier.size(64.dp)) {
            val stroke = 3.5.dp.toPx()
            val inset = stroke / 2 + 6.dp.toPx()
            val arc = androidx.compose.ui.geometry.Size(size.width - inset * 2, size.height - inset * 2)
            val topLeft = androidx.compose.ui.geometry.Offset(inset, inset)
            drawArc(track, 0f, 360f, false, topLeft, arc, style = androidx.compose.ui.graphics.drawscope.Stroke(stroke))
            if (frac > 0f) drawArc(accent, -90f, 360f * frac, false, topLeft, arc, style = androidx.compose.ui.graphics.drawscope.Stroke(stroke, cap = androidx.compose.ui.graphics.StrokeCap.Round))
        }
        androidx.compose.material3.Text(label, style = DeskLinkType.metaSmall.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = t.text, modifier = Modifier.clearAndSetSemantics {})
    }
}

/**
 * Rows on one rounded surface (24 dp corners, hairline outline) with a 1 dp hairline between every two rows, drawn here so callers
 * only list rows. A row is whatever the content emits as its own layout (a [GroupRow], a button row).
 */
@Composable
internal fun SettingsGroup(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val t = tokens
    val shape = androidx.compose.foundation.shape.RoundedCornerShape(24.dp)
    val line = t.hairline
    // Each line's top and where it starts: under the words of the row below it, to the card's end.
    val lines = androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf<List<Pair<Int, androidx.compose.ui.unit.Dp>>>(emptyList()) }
    androidx.compose.ui.layout.Layout(
        content = content,
        modifier = modifier.fillMaxWidth().clip(shape).background(t.surface, shape).cardEdge(shape)
            .drawBehind {
                lines.value.forEach { (y, start) ->
                    val left = if (layoutDirection == androidx.compose.ui.unit.LayoutDirection.Ltr) start.toPx() else 0f
                    drawRect(line, androidx.compose.ui.geometry.Offset(left, y.toFloat()), androidx.compose.ui.geometry.Size(size.width - start.toPx(), 1.dp.toPx()))
                }
            },
    ) { measurables, constraints ->
        val rule = 1.dp.roundToPx()
        val loose = constraints.copy(minHeight = 0)
        val placeables = measurables.map { it.measure(loose) }
        val height = placeables.sumOf { it.height } + rule * (placeables.size - 1).coerceAtLeast(0)
        val ys = mutableListOf<Pair<Int, androidx.compose.ui.unit.Dp>>()
        var y = 0
        placeables.forEachIndexed { i, p ->
            if (i > 0) { ys += y to org.desklink.mobile.ui.compose.components.rowTextStart(measurables[i].layoutId == org.desklink.mobile.ui.compose.components.TILE_ROW); y += rule }
            y += p.height
        }
        if (lines.value != ys) lines.value = ys
        layout(constraints.maxWidth, height) {
            var top = 0
            placeables.forEachIndexed { i, p ->
                if (i > 0) top += rule
                p.placeRelative(0, top)
                top += p.height
            }
        }
    }
}

/** For a [SettingsSection] that is a child of the page itself: 14 dp above its card, not the 32 dp between cards, so it belongs to it. */
internal fun Modifier.overCard() = layout { measurable, constraints ->
    val p = measurable.measure(constraints)
    layout(p.width, (p.height - 18.dp.roundToPx()).coerceAtLeast(0)) { p.place(0, 0) }
}

/** A section name over its card, as on All actions and Files. */
@Composable
internal fun SettingsSection(text: String, modifier: Modifier = Modifier, trailing: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = {}) {
    androidx.compose.foundation.layout.Row(modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        androidx.compose.material3.Text(
            text,
            style = DeskLinkType.group,
            color = tokens.textDim,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        trailing()
    }
}

/** The destructive action as one wide pill: error tint, the verb and the thing it ends. */
@Composable
internal fun DangerPill(text: String, onClick: () -> Unit) {
    val t = tokens
    Box(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).pressScale().clip(androidx.compose.foundation.shape.CircleShape).background(t.red.copy(alpha = 0.12f))
            .clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onClick).padding(horizontal = 20.dp, vertical = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        androidx.compose.material3.Text(text, style = DeskLinkType.rowTitle.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = t.red, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
    }
}

internal val SerifFamily = androidx.compose.ui.text.font.FontFamily(
    androidx.compose.ui.text.font.Font(R.font.instrument_serif_regular, androidx.compose.ui.text.font.FontWeight.Normal),
    androidx.compose.ui.text.font.Font(R.font.instrument_serif_italic, androidx.compose.ui.text.font.FontWeight.Normal, androidx.compose.ui.text.font.FontStyle.Italic),
)

internal val GeistMonoFamily = androidx.compose.ui.text.font.FontFamily(
    androidx.compose.ui.text.font.Font(R.font.geist_mono_regular, androidx.compose.ui.text.font.FontWeight.Normal),
    androidx.compose.ui.text.font.Font(R.font.geist_mono_medium, androidx.compose.ui.text.font.FontWeight.Medium),
)

/**
 * A page title in the serif at 40 sp, the last word of a longer title in the accent italic. The size stops growing with the system
 * text size at 1.3x, so the largest settings wrap by words instead of breaking one.
 */
@Composable
internal fun PageTitle(title: String, modifier: Modifier = Modifier) {
    val t = tokens
    val scale = androidx.compose.ui.platform.LocalDensity.current.fontScale
    val size = (40f * minOf(scale, 1.3f) / scale).sp
    val words = title.split(' ')
    val text = androidx.compose.ui.text.buildAnnotatedString {
        if (words.size < 2) append(title) else {
            append(words.dropLast(1).joinToString(" ") + " ")
            pushStyle(androidx.compose.ui.text.SpanStyle(fontStyle = androidx.compose.ui.text.font.FontStyle.Italic, color = t.accentText))
            append(words.last())
            pop()
        }
    }
    androidx.compose.material3.Text(
        text, color = t.text, modifier = modifier.semantics { heading() },
        style = TextStyle(fontFamily = SerifFamily, fontSize = size, lineHeight = size * 1.06f, letterSpacing = (-0.8).sp),
    )
}

/**
 * A pushed settings-style screen: the page background and glow, a back button, the serif title, then [content]. Like the shared
 * screen frame, with the title drawn as the other settings pages draw it.
 */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
internal fun SettingsFrame(
    title: String,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    actions: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = {},
    content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit,
) {
    Box(modifier.fillMaxSize().background(tokens.bg), contentAlignment = Alignment.TopCenter) {
        org.desklink.mobile.ui.compose.Atmosphere()
        Column(
            Modifier.widthIn(max = if (org.desklink.mobile.ui.compose.components.rememberWidthClass() == org.desklink.mobile.ui.compose.components.WidthClass.Expanded) 840.dp else 720.dp)
                .fillMaxSize().then(Modifier.screenTopPadding()).navigationBarsPadding()
                .windowInsetsPadding(androidx.compose.foundation.layout.WindowInsets.safeDrawing.only(androidx.compose.foundation.layout.WindowInsetsSides.Horizontal)).imePadding(),
        ) {
            org.desklink.mobile.ui.compose.components.ScreenHeader(onBack, actions = actions)
            PageTitle(title, Modifier.padding(horizontal = 12.dp, vertical = 4.dp))
            Box(Modifier.padding(top = 12.dp))
            content()
        }
    }
}
