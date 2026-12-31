/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import org.desklink.mobile.ui.compose.cardEdge
import androidx.compose.runtime.remember
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.offset
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.ui.draw.drawBehind
import androidx.compose.runtime.getValue
import androidx.compose.animation.core.animateFloat
import org.desklink.mobile.ui.compose.DeskLinkMotion
import org.desklink.mobile.ui.compose.DeskLinkFixed
import androidx.compose.foundation.combinedClickable
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.desklink.mobile.R
import org.desklink.mobile.ui.compose.DeskLinkShape
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.enter
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.isHighContrast
import org.desklink.mobile.ui.compose.pressScale
import org.desklink.mobile.ui.compose.pressable
import org.desklink.mobile.ui.compose.tokens

// The design's shared parts (docs/design/DESIGN-CONTRACT.md): neutral glass, hairlines, tinted icons, no cards where the design has none.

private val Radius12 = RoundedCornerShape(12.dp)
private val Radius16 = RoundedCornerShape(16.dp)
private val Radius20 = RoundedCornerShape(20.dp)
private val Radius28 = RoundedCornerShape(28.dp)

/** A neutral glass surface: [DeskLinkColors.glass] fill and a hairline, [shape]. The one recipe every glass part uses. */
@Composable
fun Modifier.glass(shape: androidx.compose.ui.graphics.Shape = Radius20, strong: Boolean = false): Modifier {
    val t = tokens
    return background(if (strong) t.glassStrong else t.glass, shape).cardEdge(shape)
}

/** The accent gradient of primary controls, the current-tab pill and the app mark: accent text colour into accent. */
@Composable
fun accentGradient(): Brush = tokens.let { Brush.linearGradient(listOf(it.accentText, it.accent)) }

// ---- header -----------------------------------------------------------------------------------------

/** The real DeskLink mark (monitor + phone) on a white tile. Appears once per screen: in the greeting on a phone, at the top of the rail on a tablet. */
@Composable
fun AppMark(modifier: Modifier = Modifier, size: Dp = 40.dp) {
    // The launcher icon's glyph alone in full colour: no tile, no clip, no hairline, transparent over the page.
    androidx.compose.foundation.Image(
        painterResource(R.drawable.app_icon_mark_color), contentDescription = stringResource(R.string.app_mark_description),
        modifier = modifier.size(size),
    )
}

@StringRes
fun greetingFor(hour: Int): Int = when {
    hour < 5 -> R.string.greeting_night
    hour < 12 -> R.string.greeting_morning
    hour < 17 -> R.string.greeting_afternoon
    else -> R.string.greeting_evening
}

/** A round glass button with one icon (search, profile): 38 dp drawn, a 48 dp target. */
@Composable
fun RoundIconButton(@DrawableRes icon: Int, description: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    Box(modifier.size(48.dp).pressScale().clip(CircleShape).clickable(role = Role.Button, onClickLabel = description, onClick = onClick), contentAlignment = Alignment.Center) {
        Box(Modifier.size(38.dp).glass(CircleShape), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = description, tint = t.text, modifier = Modifier.size(18.dp))
        }
    }
}

/**
 * The top row of Home: the mark (phone only: [showMark] false on a tablet, whose rail carries it), "Good morning" (15/600) and
 * "Welcome back" (11.5), search and profile at the end (38 dp circles, 8 dp apart). [hour] is the clock's hour (a test passes its own).
 */
@Composable
fun GreetingBar(
    onSearch: () -> Unit,
    onProfile: () -> Unit,
    modifier: Modifier = Modifier,
    showMark: Boolean = true,
    hour: Int = java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY),
) {
    val t = tokens
    Row(modifier.fillMaxWidth().heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
        if (showMark) AppMark()
        Column(Modifier.weight(1f)) {
            Text(stringResource(greetingFor(hour)), style = DeskLinkType.greeting, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis)
            Text(stringResource(R.string.greeting_welcome_back), style = DeskLinkType.greetingSub, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        // 48 dp targets drawn 38 dp wide, 8 dp apart: the targets touch (10 dp of glass between), so pull them 2 dp together.
        Row(horizontalArrangement = Arrangement.spacedBy((-2).dp)) {
            RoundIconButton(R.drawable.sym_search, stringResource(R.string.greeting_search), onSearch)
            RoundIconButton(R.drawable.sym_person, stringResource(R.string.greeting_profile), onProfile)
        }
    }
}

/** "manas-82xf" splits into the light "manas-" and the bold "82xf"; a name without a short suffix stays whole. */
fun splitDeviceName(name: String): Pair<String, String> {
    val i = name.lastIndexOf('-')
    return if (i in 1 until name.length - 1 && name.length - i - 1 <= 6) name.substring(0, i + 1) to name.substring(i + 1) else name to ""
}

/**
 * The connected computer, with no card around it: a status line (8 dp dot, "Connected" 12/600, then "· Wi-Fi · 33 ms" 12/500), the big
 * name (46 light, bold suffix; 62 on a tablet), one summary line (14) and [below] (the Now Playing chip and the three buttons; each part pads 13 dp under itself).
 * Inset 2 dp from the page edge, as the design has it. Gaps: 9 under the status, 7 under the name, 13 before [below].
 */
@Composable
fun DeviceHeader(
    name: String,
    status: String,
    statusColor: Color,
    modifier: Modifier = Modifier,
    detail: String? = null,
    summary: String? = null,
    wide: Boolean = false,
    trailing: @Composable (() -> Unit)? = null,
    below: @Composable ColumnScope.() -> Unit = {},
) {
    val t = tokens
    val (light, bold) = splitDeviceName(name)
    val lightStyle = if (wide) DeskLinkType.homeNameWide else DeskLinkType.homeName
    val boldStyle = if (wide) DeskLinkType.homeNameWideBold else DeskLinkType.homeNameBold
    Column(modifier.fillMaxWidth().padding(horizontal = 2.dp)) {
      Box {
        Column {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            // Room at the end for the computers dropdown that floats over this row, so a long status wraps before it and not under it.
            Row(Modifier.weight(1f).padding(end = if (trailing != null) 120.dp else 0.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                LiveDot(statusColor, Modifier.offset(x = (-3.5).dp), live = statusColor == t.mint)
                Text(
                    buildAnnotatedString {
                        withStyle(DeskLinkType.monoLabel.toSpanStyle().copy(color = statusColor, fontWeight = FontWeight.Medium)) { append(status) }
                        if (detail != null) withStyle(DeskLinkType.monoLabel.toSpanStyle().copy(color = t.textDim)) { append(" · $detail") }
                    },
                    style = DeskLinkType.monoLabel, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        // Clear of the floating switcher chip (48 dp, ends 34 dp down): the name starts below it.
        Spacer(Modifier.height(if (trailing != null) 18.dp else 9.dp))
        CappedFontScale(1.2f) { Text(
            buildAnnotatedString {
                withStyle(lightStyle.toSpanStyle()) { append(light) }
                if (bold.isNotEmpty()) withStyle(boldStyle.toSpanStyle().copy(fontStyle = androidx.compose.ui.text.font.FontStyle.Italic, color = t.accentText)) { append(bold) }
            },
            style = lightStyle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading(); contentDescription = name },
        ) }
        }
        // The design's monitor chip sits at the top right, over the status and name rows without making them taller.
        if (trailing != null) Box(Modifier.align(Alignment.TopEnd).offset(y = (-14).dp)) { trailing() }
      }
        if (summary != null) {
            Spacer(Modifier.height(7.dp))
            Text(org.desklink.mobile.ui.compose.ltrRun(summary), style = DeskLinkType.rowSummary, color = t.textDim)
        }
        Spacer(Modifier.height(13.dp))
        Column(content = below)
    }
}

// ---- buttons and shortcuts ----------------------------------------------------------------------------

/**
 * One of Home's three equal buttons: neutral glass (20 dp corners), a 38 dp strong-glass tile with the hue-tinted 21 dp icon, a 12/600
 * label 8 dp under it. At least 84 dp tall, a 48 dp target at any size.
 */
@Composable
fun ActionButton(
    @DrawableRes icon: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, hue: Color = IconHues.computer, enabled: Boolean = true,
    /** A tap while [enabled] is false (dimmed): says why. Without it a dimmed button does nothing. */
    onDisabledClick: (() -> Unit)? = null,
) {
    val t = tokens
    val tint = t.hueTint(hue)
    CappedFontScale(1.3f) { Column(
        modifier.heightIn(min = 84.dp).pressScale().glass(Radius20).clip(Radius20)
            .clickable(enabled = enabled || onDisabledClick != null, role = Role.Button, onClick = if (enabled) onClick else onDisabledClick ?: onClick)
            .graphicsLayer { alpha = if (enabled) 1f else 0.5f }
            .padding(horizontal = 4.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        Box(Modifier.size(38.dp).background(t.glassStrong, RoundedCornerShape(13.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = tint.glyph, modifier = Modifier.size(21.dp))
        }
        Spacer(Modifier.height(8.dp))
        Text(label, style = DeskLinkType.actionLabel, color = t.text, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
    } }
}

/** A shortcut: no card, a 56 dp tinted icon tile (19 dp corners, 23 dp icon) and its 12/500 label 10 dp under it. Four to a row on Home, 8 dp apart. */
@Composable
fun ShortcutItem(
    @DrawableRes icon: Int, label: String, onClick: () -> Unit, modifier: Modifier = Modifier, hue: Color = IconHues.clipboard, enabled: Boolean = true,
    /** A tap while [enabled] is false (dimmed): says why. Without it a dimmed shortcut does nothing. */
    onDisabledClick: (() -> Unit)? = null,
) {
    val t = tokens
    val tint = t.hueTint(hue)
    CappedFontScale(1.3f) { Column(
        modifier.pressScale().clip(Radius16)
            .clickable(enabled = enabled || onDisabledClick != null, role = Role.Button, onClick = if (enabled) onClick else onDisabledClick ?: onClick).heightIn(min = 48.dp)
            .graphicsLayer { alpha = if (enabled) 1f else 0.5f },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(56.dp).background(tint.tile, RoundedCornerShape(19.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(icon), contentDescription = null, tint = tint.glyph, modifier = Modifier.size(23.dp))
        }
        Spacer(Modifier.height(10.dp))
        Text(label, style = DeskLinkType.shortcutLabel, color = t.textDim, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
    } }
}

enum class PillKind { PRIMARY, GLASS, TEXT }

/** A stadium button, 48 dp tall at least: PRIMARY (accent gradient), GLASS (neutral) or TEXT (the accent word alone). */
@Composable
fun PillButton(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, kind: PillKind = PillKind.PRIMARY, @DrawableRes icon: Int? = null, enabled: Boolean = true) {
    val t = tokens
    val shape = DeskLinkShape.stadium
    val fg = when (kind) { PillKind.PRIMARY -> t.onAccent; PillKind.GLASS -> t.text; PillKind.TEXT -> t.accentText }
    val base = modifier.heightIn(min = 48.dp).pressScale().clip(shape)
    val filled = when (kind) {
        PillKind.PRIMARY -> base.background(accentGradient(), shape)
        PillKind.GLASS -> base.glass(shape, strong = true)
        PillKind.TEXT -> base
    }
    Row(
        filled.clickable(enabled = enabled, role = Role.Button, onClick = onClick).graphicsLayer { alpha = if (enabled) 1f else 0.5f }.padding(horizontal = 20.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
    ) {
        if (icon != null) Icon(painterResource(icon), contentDescription = null, tint = fg, modifier = Modifier.size(20.dp))
        Text(label, style = DeskLinkType.label.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold), color = fg, maxLines = 2, textAlign = TextAlign.Center)
    }
}

// ---- structure ------------------------------------------------------------------------------------------

/**
 * The Now Playing chip: a 38 dp cover, title 13/600, artist 11.5, a 2 dp progress line and a 34 dp play/pause (a 48 dp target). Glass,
 * 20 dp corners, padding 10/12 (5 under the target), 11 dp between. The whole chip opens Now Playing. [progress] 0..1.
 */
@Composable
fun NowPlayingChip(
    title: String,
    artist: String,
    progress: Float,
    playing: Boolean,
    onOpen: () -> Unit,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
    toggleLabel: String,
    cover: (@Composable BoxScope.() -> Unit)? = null,
    /** Draws the play/pause glyph (a morph); default is a plain swap. */
    toggleIcon: (@Composable () -> Unit)? = null,
) {
    val t = tokens
    val chipSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    Row(
        modifier.fillMaxWidth().pressScale(chipSource).glass(Radius20).clip(Radius20).clickable(interactionSource = chipSource, indication = androidx.compose.material3.ripple(), role = Role.Button, onClick = onOpen).padding(start = 10.dp, top = 5.5.dp, bottom = 5.5.dp, end = 5.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp),
    ) {
        Box(Modifier.size(38.dp).clip(Radius12).then(if (cover == null) Modifier.background(accentGradient()) else Modifier), contentAlignment = Alignment.Center) {
            if (cover != null) cover() else Icon(painterResource(R.drawable.sym_music_note), contentDescription = null, tint = t.onAccent, modifier = Modifier.size(20.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = DeskLinkType.chipTitle, color = t.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(artist, style = DeskLinkType.chipArtist, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Spacer(Modifier.height(6.dp))
            Box(Modifier.fillMaxWidth().height(2.dp).background(t.hairline, CircleShape)) {
                Box(Modifier.fillMaxWidth(progress.coerceIn(0f, 1f)).height(2.dp).background(t.text, CircleShape))
            }
        }
        Box(Modifier.size(48.dp).pressScale().clip(CircleShape).clickable(role = Role.Button, onClickLabel = toggleLabel, onClick = onToggle), contentAlignment = Alignment.Center) {
            Box(Modifier.size(34.dp).background(t.inverse, CircleShape), contentAlignment = Alignment.Center) {
                if (toggleIcon != null) toggleIcon()
                else Icon(painterResource(if (playing) R.drawable.sym_pause else R.drawable.sym_play_arrow), contentDescription = toggleLabel, tint = t.onInverse, modifier = Modifier.size(16.dp))
            }
        }
    }
}

/** The design's three document tiles: a coloured band over the top 42 % and a pale page below it (fixed art, the same in light and dark). */
enum class FileTone(val band: Pair<Color, Color>, val page: Pair<Color, Color>) {
    PLUM(DeskLinkFixed.bandA.let { it[0] to it[1] }, DeskLinkFixed.sheetA.let { it[0] to it[1] }),
    BLUE(DeskLinkFixed.bandB.let { it[0] to it[1] }, DeskLinkFixed.sheetB.let { it[0] to it[1] }),
    RED(DeskLinkFixed.bandC.let { it[0] to it[1] }, DeskLinkFixed.sheetC.let { it[0] to it[1] }),
}

/**
 * A document preview tile ("Just arrived"): 3:4, 16 dp corners, a kind badge ("PDF") 8 dp from the corner, the name (12.5/600, one
 * line) 10 dp under it and the size (11/500). [preview] draws a thumbnail; without it the tile is the [tone] art (or, with only [hue],
 * a tinted gradient) and faint text lines.
 */
@Composable
fun FileTile(
    name: String,
    meta: String,
    kind: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    hue: Color = IconHues.bucket,
    tone: FileTone? = null,
    preview: (@Composable BoxScope.() -> Unit)? = null,
) {
    val t = tokens
    val shape = Radius16
    // The ripple stays on the picture; the whole tile takes the tap.
    val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    CappedFontScale(1.3f) { Column(modifier.pressScale().clickable(interactionSource = source, indication = null, role = Role.Button, onClick = onClick), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(3f / 4f).clip(shape)
                .background(if (t.isHighContrast) Brush.verticalGradient(listOf(t.surface2, t.surface2)) else if (tone != null) Brush.linearGradient(listOf(tone.page.first, tone.page.second)) else Brush.verticalGradient(listOf(hue.copy(alpha = 0.55f), hue.copy(alpha = 0.18f))))
                .cardEdge(shape),
        ) {
            if (preview != null) preview() else {
                if (tone != null && !t.isHighContrast) Box(Modifier.fillMaxWidth().fillMaxHeight(0.42f).background(Brush.linearGradient(listOf(tone.band.first, tone.band.second))))
                // Four faint lines from 52 % down, 3 dp thick, 7 dp apart.
                BoxWithLines()
            }
            Text(
                kind, style = DeskLinkType.badge, color = DarkLabel,
                modifier = Modifier.align(Alignment.BottomStart).padding(8.dp).background(org.desklink.mobile.ui.compose.DeskLinkFixed.overPictureBg, RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
            )
            Box(Modifier.matchParentSize().indication(source, androidx.compose.material3.ripple()))
        }
        Text(name, style = DeskLinkType.tileName, color = t.text, maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.padding(top = 7.dp))
        Text(org.desklink.mobile.ui.compose.ltrRun(meta), style = DeskLinkType.tileMeta, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
    } }
}

/** The tile's faint "text" lines: they start 52 % down, 12 dp in from each side. */
private val DarkLabel get() = org.desklink.mobile.ui.compose.DeskLinkFixed.overPicture

@Composable
private fun BoxScope.BoxWithLines() {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.matchParentSize()) {
        val top = maxHeight * 0.52f
        Column(Modifier.padding(start = 12.dp, end = 12.dp, top = top), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            repeat(4) { i -> Box(Modifier.fillMaxWidth().height(3.dp).background(DeskLinkFixed.sheetInk.copy(alpha = if (i == 0) 0.22f else 0.16f), CircleShape)) }
        }
    }
}


/**
 * The design's `.tcard`: the name (14.5/700) and meta (11.5/500 dim) on one baseline above a dark block (`.tpv`: #06080C, 18 dp radius,
 * 13 x 15 inside, 11/1.65 mono, a 1 dp inner hairline) holding the last lines and a 6 x 12 blinking cursor. [selected] rings the block
 * 2 dp in the accent (eased); [trailing] is a control at the end of the header (its own 48 dp target); [footer] sits under the block
 * inside the tap area; [emptyHint] stands in for lines not printed yet.
 */
@Composable
fun TerminalPreviewBlock(
    name: String, meta: String, lines: List<String>, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null,
    selected: Boolean = false, trailing: (@Composable () -> Unit)? = null, footer: (@Composable () -> Unit)? = null, emptyHint: String? = null,
) {
    val t = tokens
    val reduced = org.desklink.mobile.ui.compose.LocalReducedMotion.current
    val ring by androidx.compose.animation.animateColorAsState(if (selected) t.accentText else Color.Transparent, androidx.compose.animation.core.tween(if (reduced) 0 else DeskLinkMotion.BASE), label = "term-ring")
    val focused = androidx.compose.ui.platform.LocalWindowInfo.current.isWindowFocused
    // A timer, not an infinite transition: that recomposed every card on every frame just to flip a cursor twice a second.
    var cursorOn by remember { mutableStateOf(true) }
    StartedEffect(reduced, focused) {
        cursorOn = true
        while (!reduced && focused) {
            kotlinx.coroutines.delay(550)
            cursorOn = !cursorOn
        }
    }
    val shape = RoundedCornerShape(18.dp)
    val hair = t.hairline
    Box(modifier.fillMaxWidth()) {
        Column(
            Modifier.fillMaxWidth().then(if (onClick != null) Modifier.pressScale().clip(Radius20).selectable(selected = selected, role = Role.Button, onClick = onClick) else Modifier),
        ) {
            val big = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f
            if (big) {
                // At a large font the name takes its own lines and the meta goes under it.
                Column(Modifier.fillMaxWidth().heightIn(min = if (trailing != null) 48.dp else 0.dp).padding(start = 2.dp, end = if (trailing != null) 48.dp else 2.dp, bottom = 8.dp), verticalArrangement = Arrangement.Center) {
                    Text(name, style = DeskLinkType.cardName, color = t.text, maxLines = 3, overflow = TextOverflow.Ellipsis)
                    Text(org.desklink.mobile.ui.compose.ltrRun(meta), style = DeskLinkType.cardMeta, color = t.textDim, maxLines = 2)
                }
            } else {
                Row(Modifier.fillMaxWidth().heightIn(min = if (trailing != null) 48.dp else 0.dp).padding(start = 2.dp, end = if (trailing != null) 48.dp else 2.dp, bottom = if (trailing != null) 0.dp else 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = if (trailing != null) Alignment.CenterVertically else Alignment.Bottom) {
                    // The name takes what the meta leaves (fill), so a short name still pushes the meta to the end of the row.
                    Text(name, style = DeskLinkType.cardName, color = t.text, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(org.desklink.mobile.ui.compose.ltrRun(meta), style = DeskLinkType.cardMeta, color = t.textDim, maxLines = 1)
                }
            }
            Column(
                Modifier.fillMaxWidth()
                    .drawBehind { if (ring.alpha > 0f) drawRoundRect(ring, topLeft = androidx.compose.ui.geometry.Offset(-1.dp.toPx(), -1.dp.toPx()), size = androidx.compose.ui.geometry.Size(size.width + 2.dp.toPx(), size.height + 2.dp.toPx()), cornerRadius = androidx.compose.ui.geometry.CornerRadius(19.dp.toPx()), style = androidx.compose.ui.graphics.drawscope.Stroke(2.dp.toPx())) }
                    .background(DeskLinkFixed.termBg, shape).border(1.dp, hair, shape).padding(horizontal = 15.dp, vertical = 13.dp),
            ) {
                if (lines.isEmpty() && emptyHint != null) Text(emptyHint, style = DeskLinkType.monoPreview, color = DeskLinkFixed.termFg.copy(alpha = 0.6f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                lines.takeLast(4).forEach { line ->
                    Text(termLine(org.desklink.mobile.ui.compose.ltrRun(line)), style = DeskLinkType.monoPreview, color = DeskLinkFixed.termFg, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis)
                }
                Box(Modifier.padding(top = 2.dp).size(width = 6.dp, height = 12.dp).graphicsLayer { alpha = if (cursorOn) 1f else 0f }.background(DeskLinkFixed.termFg))
            }
            footer?.invoke()
        }
        trailing?.let { Box(Modifier.align(Alignment.TopEnd)) { it() } }
    }
}

private val RowShape = RoundedCornerShape(18.dp)

/** Draws and touches [by] past both sides without taking more room in the layout. */
private fun Modifier.spread(by: Dp): Modifier = layout { measurable, constraints ->
    val extra = by.roundToPx()
    val p = measurable.measure(constraints.offset(horizontal = extra * 2))
    layout(p.width - extra * 2, p.height) { p.place(-extra, 0) }
}

/**
 * The design's `.item`: a 54 x 70 thumbnail (or [leading], [leadingSize]), a 14.5/650 title and a 12/500 dim meta line (one line each,
 * ellipsized; two at a large font), 14 between them and the end control, 15 above and below. [chevron] is the 16 dp faint arrow.
 * [selected] puts the row on glass, spread 12 dp past its sides (the open item of a two-pane list). The row has no side padding:
 * the screen's 12 dp is the list's content padding.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun ListRow(
    title: String,
    meta: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    /** A file name: a name without spaces stays on one line and loses its middle (never broken between two letters); one with spaces wraps. */
    fileName: Boolean = false,
    onLongClick: (() -> Unit)? = null,
    onLongClickLabel: String? = null,
    chevron: Boolean = true,
    leadingSize: androidx.compose.ui.unit.DpSize = androidx.compose.ui.unit.DpSize(54.dp, 70.dp),
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val t = tokens
    val reduced = org.desklink.mobile.ui.compose.LocalReducedMotion.current
    val wash by androidx.compose.animation.core.animateFloatAsState(if (selected) 1f else 0f, androidx.compose.animation.core.tween(if (reduced) 0 else DeskLinkMotion.BASE), label = "row-select")
    val glassColor = t.glass
    val big = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f
    Row(
        // The touch, its ripple and the selected wash all fill one rounded shape 12 dp past the words, not a hard box round them.
        modifier.fillMaxWidth().spread(12.dp).clip(RowShape)
            .drawBehind { if (wash > 0f) drawRect(glassColor.copy(alpha = glassColor.alpha * wash)) }
            .then(
                if (onLongClick == null) Modifier.selectable(selected = selected, role = Role.Button, onClick = onClick)
                else Modifier.combinedClickable(role = Role.Button, onLongClick = onLongClick, onLongClickLabel = onLongClickLabel, onClick = onClick)
                    .semantics { this.selected = selected },
            )
            .heightIn(min = 48.dp).padding(horizontal = 12.dp, vertical = 15.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (leading != null) Box(Modifier.size(leadingSize).clip(Radius12)) { leading() }
        Column(Modifier.weight(1f)) {
            Text(
                title, style = DeskLinkType.itemTitle, color = t.text,
                maxLines = if (fileName && title.none(Char::isWhitespace)) 1 else if (big) 3 else 1,
                overflow = if (fileName) TextOverflow.MiddleEllipsis else TextOverflow.Ellipsis,
            )
            Text(meta, style = DeskLinkType.itemMeta, color = t.textDim, maxLines = if (big) 3 else 1, overflow = TextOverflow.Ellipsis)
        }
        trailing?.invoke()
        if (chevron) Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(16.dp))
    }
}

/**
 * The design's `.fl` chips: 6 apart, each 7 x 11 dp inside a hairline (12.5/600 dim); the selected one is filled with the text colour
 * and shows the background colour. One row; it scrolls sideways when it does not fit. Each is a 48 dp target (the pill is smaller).
 */
@Composable
fun FilterChips(options: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    val t = tokens
    val reduced = org.desklink.mobile.ui.compose.LocalReducedMotion.current
    val haptics = rememberDeskHaptics()
    val ms = if (reduced) 0 else DeskLinkMotion.BASE
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        options.forEachIndexed { i, label ->
            val on = i == selected
            val fill by androidx.compose.animation.animateColorAsState(if (on) t.text else Color.Transparent, androidx.compose.animation.core.tween(ms), label = "chip-fill")
            val ink by androidx.compose.animation.animateColorAsState(if (on) t.bg else t.textDim, androidx.compose.animation.core.tween(ms), label = "chip-ink")
            val shape = androidx.compose.foundation.shape.CircleShape
            val source = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
            Box(
                Modifier.selectable(selected = on, interactionSource = source, indication = null, role = Role.RadioButton, onClick = { if (!on) haptics.perform(Haptic.TICK); onSelect(i) }).minimumInteractiveComponentSize(),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    label, style = DeskLinkType.chip, color = ink, maxLines = 1,
                    modifier = Modifier.pressable(source, shape).background(fill, shape).border(1.dp, if (on) Color.Transparent else t.hairline, shape).padding(horizontal = 11.dp, vertical = 7.dp),
                )
            }
        }
    }
}

/** The translucent 28 dp pane of a two-pane screen: glass at 55 %, a 70 % hairline, 24 dp inside, 14 between its blocks (`.split>.d`). */
@Composable
fun DetailPane(modifier: Modifier = Modifier, padding: Dp = 24.dp, content: @Composable ColumnScope.() -> Unit) {
    val t = tokens
    Column(
        modifier.background(t.glass.copy(alpha = t.glass.alpha * 0.55f), Radius28).border(1.dp, t.hairline.copy(alpha = t.hairline.alpha * 0.7f), Radius28).clip(Radius28).padding(padding),
        verticalArrangement = Arrangement.spacedBy(14.dp),
        content = content,
    )
}
