/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.layoutId
import kotlin.math.roundToInt
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskButtonStyle
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkSpacing
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.StadiumButton
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.tokens

/** Light status-bar icons while a dark screen (scanner, terminal) is up, in either theme. */
@Composable
fun DarkSystemBars() {
    val view = androidx.compose.ui.platform.LocalView.current
    androidx.compose.runtime.DisposableEffect(view) {
        val window = (view.context as? android.app.Activity)?.window
        val controller = window?.let { androidx.core.view.WindowCompat.getInsetsController(it, view) }
        val old = controller?.isAppearanceLightStatusBars
        controller?.isAppearanceLightStatusBars = false
        onDispose { old?.let { controller.isAppearanceLightStatusBars = it } }
    }
}

/**
 * A pushed screen's top row: the round Back (48 dp target) and optional actions on the right. The screen's title is under it.
 */
@Composable
fun ScreenHeader(onBack: () -> Unit, modifier: Modifier = Modifier, actions: @Composable RowScope.() -> Unit = {}) {
    Row(modifier.fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 7.dp), verticalAlignment = Alignment.CenterVertically) {
        CircleIconButton(R.drawable.sym_arrow_back, stringResource(R.string.navigate_up), onBack)
        Spacer(Modifier.weight(1f))
        actions()
    }
}

/**
 * How far a tab's big title has folded away while its list scrolls: 0 (whole) to 1 (small title, no subtitle). Scrolling up folds
 * it before the list moves, scrolling back down unfolds it once the list is at its top: the top bar of the tab roots.
 * Hand [connection] to `Modifier.nestedScroll` on the screen's root and [fraction] to [LargeTitle].
 */
@androidx.compose.runtime.Stable
class HeaderCollapse(private val maxPx: Float) {
    private var offset by androidx.compose.runtime.mutableFloatStateOf(0f)
    val fraction: Float get() = if (maxPx <= 0f) 0f else (-offset / maxPx).coerceIn(0f, 1f)

    val connection = object : androidx.compose.ui.input.nestedscroll.NestedScrollConnection {
        override fun onPreScroll(available: Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): Offset {
            if (available.y >= 0f || offset <= -maxPx) return Offset.Zero
            val next = (offset + available.y).coerceAtLeast(-maxPx)
            val used = next - offset
            offset = next
            return Offset(0f, used)
        }

        override fun onPostScroll(consumed: Offset, available: Offset, source: androidx.compose.ui.input.nestedscroll.NestedScrollSource): Offset {
            if (available.y <= 0f || offset >= 0f) return Offset.Zero
            val next = (offset + available.y).coerceAtMost(0f)
            val used = next - offset
            offset = next
            return Offset(0f, used)
        }
    }

    /** What a finger needs to travel to fold the title completely. */
    companion object {
        const val DISTANCE_DP = 56
    }
}

@Composable
fun rememberHeaderCollapse(): HeaderCollapse {
    val px = with(androidx.compose.ui.platform.LocalDensity.current) { HeaderCollapse.DISTANCE_DP.dp.toPx() }
    return remember(px) { HeaderCollapse(px) }
}

/**
 * The big title of a tab (30 sp, 22 sp once [collapse] is 1) and its trailing control, then a dim line full width under both
 * (it folds away with [collapse]). The row is as tall as its tallest part, so a 48 dp control sets it and a small chip does not.
 */
@Composable
fun LargeTitle(title: String, modifier: Modifier = Modifier, subtitle: String? = null, collapse: Float = 0f, trailing: @Composable RowScope.() -> Unit = {}) {
    val size = (30f - 8f * collapse).sp
    Column(modifier.fillMaxWidth().padding(start = 20.dp, end = 12.dp, bottom = 14.dp - (6 * collapse).dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                title, fontSize = size, lineHeight = size * 1.2f, fontWeight = FontWeight.Medium, letterSpacing = (-0.3).sp, maxLines = 2, overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            trailing()
        }
        if (subtitle != null) {
            Text(
                subtitle, fontSize = 13.sp, lineHeight = 18.sp, color = tokens.textDim, maxLines = 4, overflow = TextOverflow.Ellipsis,
                // Folds by height and fades, so the list below moves up with the finger instead of jumping.
                modifier = Modifier
                    .padding(top = 2.dp)
                    .layout { measurable, constraints ->
                        val placeable = measurable.measure(constraints)
                        val h = (placeable.height * (1f - collapse)).roundToInt()
                        layout(placeable.width, h) { placeable.placeWithLayer(0, 0) { alpha = 1f - collapse } }
                    },
            )
        }
    }
}

/** "Open on arch-desk", "Quick actions": 14/500 in the accent colour, 16 dp inset, a heading for TalkBack. */
@Composable
fun SectionLabel(text: String, modifier: Modifier = Modifier, trailing: @Composable RowScope.() -> Unit = {}) {
    // Measured like a row: a trailing item ("2 need your OK") that would squeeze the label to "Permis|sions" goes under it, at the end.
    TextAndTrailing(
        modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 4.dp),
        text = { Text(text, style = DeskLinkType.section, color = if (LocalFlatRows.current) tokens.textDim else tokens.accentText, modifier = Modifier.semantics { heading() }) },
        trailing = trailing,
    )
}

/** Settings pages set this: their section names are dim, not in the accent. */
val LocalFlatRows = androidx.compose.runtime.compositionLocalOf { false }

/**
 * A settings row on its group's surface: a tile in its feature's colour ([hue]), title, a dim line (mono for names and keys), and
 * whatever sits on the right. A switch row is one toggle for TalkBack; the switch itself only shows the state.
 */
@Composable
fun GroupRow(
    title: String,
    modifier: Modifier = Modifier,
    @DrawableRes icon: Int? = null,
    subtitle: String? = null,
    monoSubtitle: Boolean = false,
    titleColor: Color = tokens.text,
    hue: Color? = icon?.let { org.desklink.mobile.ui.compose.iconHue(it) },
    checked: Boolean? = null,
    enabled: Boolean = true,
    onClick: (() -> Unit)? = null,
    /** A trailing chevron: the row opens something. */
    chevron: Boolean = false,
    /** A dimmed row still answers a tap: with why it is off and how to turn it on. */
    onDisabledClick: (() -> Unit)? = null,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    val t = tokens
    val tile = icon != null && rowTilesFit()
    val haptics = rememberDeskHaptics()
    val action = when {
        !enabled && onDisabledClick != null -> Modifier.clickable(onClick = onDisabledClick)
        checked != null && onClick != null -> Modifier.toggleable(value = checked, enabled = enabled, role = Role.Switch) { haptics.toggle(!checked); onClick() }
        onClick != null -> Modifier.clickable(enabled = enabled, onClick = onClick)
        // A switch the phone only shows (set at the desk): still announced as a switch, and as off or on.
        checked != null -> Modifier.toggleable(value = checked, enabled = false, role = Role.Switch) {}
        else -> Modifier
    }
    Row(
        modifier
            .then(if (tile) Modifier.layoutId(TILE_ROW) else Modifier)
            .fillMaxWidth()
            .then(action)
            .alpha(if (enabled) 1f else 0.55f)
            .heightIn(min = 56.dp)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (tile) t.hueTint(hue!!).let { IconTile(icon!!, size = 38.dp, radius = 11.dp, container = it.tile, content = it.glyph) }
        TextAndTrailing(
            Modifier.weight(1f),
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(title, style = DeskLinkType.rowTitle, color = titleColor)
                    subtitle?.let {
                        Text(
                            it,
                            style = if (monoSubtitle) TextStyle(fontFamily = MonoFamily, fontSize = 13.sp) else DeskLinkType.rowSummary,
                            // Never cut: what a setting says is what it does (and a command to copy must be whole).
                            color = t.textDim,
                        )
                    }
                }
            },
            keepWordsWhole = !monoSubtitle,
            // The switch is measured with the words: it goes under them when beside it a word would break.
            trailing = {
                trailing()
                if (checked != null) Switch(checked = checked, onCheckedChange = null, enabled = enabled, colors = deskSwitchColors())
            },
        )
        if (chevron) Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textDim, modifier = Modifier.size(22.dp))
    }
}

/** A [GroupRow] with a tile says so to its group, whose dividers then start under the words ([rowTextStart]). */
internal const val TILE_ROW = "tile-row"

/** At a large text size the words need the tile's room. */
@Composable
internal fun rowTilesFit(): Boolean = androidx.compose.ui.platform.LocalDensity.current.fontScale <= org.desklink.mobile.ui.compose.TextScale.LARGE

/** Where a row's words begin: 16 dp in, past the 38 dp tile and its 12 dp gap when there is one. */
internal fun rowTextStart(tile: Boolean) = if (tile) 66.dp else 16.dp

/** The width a row's words keep beside what trails them (a button); with less, the button goes under the words. */
private val TEXT_MIN = 120.dp

/**
 * Whether a row's trailing part ([trailingWidth] px, a button) goes under its words instead of beside them: beside, the words would
 * keep under [textMin] of [maxWidth] and break inside words ("Off / on / man / as-8 / 2xf" at a large font, F47).
 */
internal fun stacksTrailing(maxWidth: Int, trailingWidth: Int, gap: Int, textMin: Int): Boolean =
    trailingWidth > 0 && maxWidth - trailingWidth - gap < textMin

/**
 * A row's words and what trails them: side by side while the words keep [TEXT_MIN] and their longest word whole, else the
 * trailing part under them, at the end.
 */
@Composable
internal fun TextAndTrailing(
    modifier: Modifier,
    text: @Composable () -> Unit,
    trailing: @Composable RowScope.() -> Unit,
    /** Off for words that may break anywhere (a path or a key in mono): their whole length is not a word to keep. */
    keepWordsWhole: Boolean = true,
) {
    androidx.compose.ui.layout.Layout(
        content = { text(); Row(verticalAlignment = Alignment.CenterVertically, content = trailing) },
        modifier = modifier,
    ) { measurables, constraints ->
        val (words, tail) = measurables
        val gap = 14.dp.roundToPx()
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val end = tail.measure(loose)
        // A text's smallest width is its longest word: less than that beside the trailing part breaks it ("Notification|s").
        val longestWord = if (keepWordsWhole) words.minIntrinsicWidth(Constraints.Infinity) else 0
        if (!stacksTrailing(constraints.maxWidth, end.width, gap, maxOf(TEXT_MIN.roundToPx(), longestWord))) {
            val room = if (end.width > 0) constraints.maxWidth - end.width - gap else constraints.maxWidth
            val body = words.measure(loose.copy(maxWidth = room.coerceAtLeast(0)))
            val height = maxOf(body.height, end.height, constraints.minHeight)
            // As wide as asked (a row fills its slot), else only as wide as it needs (a banner hugs its words).
            val width = maxOf(constraints.minWidth, body.width + (if (end.width > 0) gap + end.width else 0))
            layout(width, height) {
                // placeRelative: in a right-to-left layout the words start at the right and what trails them is on the left.
                body.placeRelative(0, (height - body.height) / 2)
                end.placeRelative(width - end.width, (height - end.height) / 2)
            }
        } else {
            val body = words.measure(loose)
            val spacing = 8.dp.roundToPx()
            val height = maxOf(body.height + spacing + end.height, constraints.minHeight)
            val width = maxOf(constraints.minWidth, body.width, end.width)
            layout(width, height) {
                body.placeRelative(0, 0)
                end.placeRelative(width - end.width, body.height + spacing)
            }
        }
    }
}

/** A glyph in a circle of the faint fill: quick actions, the clipboard row, media. */
@Composable
fun IconCircle(@DrawableRes icon: Int, size: Dp, iconSize: Dp, modifier: Modifier = Modifier, background: Color = tokens.fill, tint: Color = tokens.text) {
    Box(modifier.size(size).background(background, CircleShape), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), contentDescription = null, tint = tint, modifier = Modifier.size(iconSize))
    }
}
