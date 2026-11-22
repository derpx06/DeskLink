/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.components

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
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
    return background(if (strong) t.glassStrong else t.glass, shape).border(1.dp, t.hairline, shape)
}

/** The accent gradient of primary controls, the current-tab pill and the app mark: accent text colour into accent. */
@Composable
fun accentGradient(): Brush = tokens.let { Brush.linearGradient(listOf(it.accentText, it.accent)) }

// ---- header -----------------------------------------------------------------------------------------

/** The real DeskLink mark (monitor + phone) on a white tile. Appears once per screen: in the greeting on a phone, at the top of the rail on a tablet. */
@Composable
fun AppMark(modifier: Modifier = Modifier, size: Dp = 40.dp) {
    val shape = RoundedCornerShape(size * 0.3f)
    Box(
        modifier.size(size).background(Brush.verticalGradient(listOf(Color.White, Color(0xFFEDF1FA))), shape).border(1.dp, tokens.hairline, shape).padding(size * 0.125f),
        contentAlignment = Alignment.Center,
    ) {
        Icon(painterResource(R.drawable.desklink_mark), contentDescription = stringResource(R.string.app_mark_description), tint = Color.Unspecified, modifier = Modifier.fillMaxSize())
    }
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
            Text(stringResource(R.string.greeting_welcome_back), style = DeskLinkType.greetingSub, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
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
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.size(8.dp).background(statusColor, CircleShape))
                Text(
                    buildAnnotatedString {
                        withStyle(DeskLinkType.statusWord.toSpanStyle().copy(color = statusColor)) { append(status) }
                        if (detail != null) withStyle(DeskLinkType.statusRest.toSpanStyle().copy(color = t.textDim)) { append(" · $detail") }
                    },
                    style = DeskLinkType.statusRest, color = t.textDim, maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.height(9.dp))
        CappedFontScale(1.2f) { Text(
            buildAnnotatedString {
                withStyle(lightStyle.toSpanStyle()) { append(light) }
                if (bold.isNotEmpty()) withStyle(boldStyle.toSpanStyle()) { append(bold) }
            },
            style = lightStyle, color = t.text, maxLines = 2, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.semantics { heading(); contentDescription = name },
        ) }
        }
        // The design's monitor chip sits at the top right, over the status and name rows without making them taller.
        if (trailing != null) Box(Modifier.align(Alignment.TopEnd).offset(y = (-8).dp)) { trailing() }
      }
        if (summary != null) {
            Spacer(Modifier.height(7.dp))
            Text(summary, style = DeskLinkType.rowSummary, color = t.textDim)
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
    Row(
        modifier.fillMaxWidth().glass(Radius20).clip(Radius20).clickable(role = Role.Button, onClick = onOpen).padding(start = 10.dp, top = 5.5.dp, bottom = 5.5.dp, end = 5.dp),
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
        Box(Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClickLabel = toggleLabel, onClick = onToggle), contentAlignment = Alignment.Center) {
            Box(Modifier.size(34.dp).background(t.inverse, CircleShape), contentAlignment = Alignment.Center) {
                if (toggleIcon != null) toggleIcon()
                else Icon(painterResource(if (playing) R.drawable.sym_pause else R.drawable.sym_play_arrow), contentDescription = toggleLabel, tint = t.onInverse, modifier = Modifier.size(16.dp))
            }
        }
    }
}

/** The design's three document tiles: a coloured band over the top 42 % and a pale page below it (fixed art, the same in light and dark). */
enum class FileTone(val band: Pair<Color, Color>, val page: Pair<Color, Color>) {
    PLUM(Color(0xFF9C2F8E) to Color(0xFF5A1D63), Color(0xFFF5D3EC) to Color(0xFFCF9CC7)),
    BLUE(Color(0xFF3B5BB5) to Color(0xFF223A7D), Color(0xFFEEF2FC) to Color(0xFFC9D4F2)),
    RED(Color(0xFFD65A5A) to Color(0xFF9A2F3B), Color(0xFFFDEAEA) to Color(0xFFEFB9B9)),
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
    CappedFontScale(1.3f) { Column(modifier.pressScale().clickable(role = Role.Button, onClick = onClick), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(3f / 4f).clip(shape)
                .background(if (t.isHighContrast) Brush.verticalGradient(listOf(t.surface2, t.surface2)) else if (tone != null) Brush.linearGradient(listOf(tone.page.first, tone.page.second)) else Brush.verticalGradient(listOf(hue.copy(alpha = 0.55f), hue.copy(alpha = 0.18f))))
                .border(1.dp, t.hairline, shape),
        ) {
            if (preview != null) preview() else {
                if (tone != null && !t.isHighContrast) Box(Modifier.fillMaxWidth().fillMaxHeight(0.42f).background(Brush.linearGradient(listOf(tone.band.first, tone.band.second))))
                // Four faint lines from 52 % down, 3 dp thick, 7 dp apart.
                BoxWithLines()
            }
            Text(
                kind, style = DeskLinkType.badge, color = DarkLabel,
                modifier = Modifier.align(Alignment.BottomStart).padding(8.dp).background(Color(0xB30A0C11), RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
        Text(name, style = DeskLinkType.tileName, color = t.text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 7.dp))
        Text(meta, style = DeskLinkType.tileMeta, color = t.textDim, maxLines = 1, overflow = TextOverflow.Ellipsis)
    } }
}

/** The tile's faint "text" lines: they start 52 % down, 12 dp in from each side. */
@Composable
private fun BoxScope.BoxWithLines() {
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.matchParentSize()) {
        val top = maxHeight * 0.52f
        Column(Modifier.padding(start = 12.dp, end = 12.dp, top = top), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            repeat(4) { i -> Box(Modifier.fillMaxWidth().height(3.dp).background(Color(0xFF141828).copy(alpha = if (i == 0) 0.22f else 0.16f), CircleShape)) }
        }
    }
}

private val DarkLabel = Color(0xFFFFFFFF)

/** A terminal session: its name (14.5/700) and size above (2 dp in), then the dark block (18 dp corners, 13/15 padding) with the last lines in 11 mono and a cursor. */
@Composable
fun TerminalPreviewBlock(name: String, meta: String, lines: List<String>, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null) {
    val t = tokens
    Column(modifier.fillMaxWidth().then(if (onClick != null) Modifier.pressScale() else Modifier), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.padding(horizontal = 2.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
            Text(name, style = DeskLinkType.blockTitle, color = t.text, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(meta, style = DeskLinkType.blockMeta, color = t.textDim, maxLines = 1)
        }
        Column(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(Radius18).then(if (onClick != null) Modifier.clickable(role = Role.Button, onClickLabel = name, onClick = onClick) else Modifier)
                .background(t.terminalBg, Radius18).border(1.dp, t.hairline, Radius18).padding(horizontal = 15.dp, vertical = 13.dp),
        ) {
            val shown = lines.takeLast(4)
            shown.forEachIndexed { i, line ->
                val text: @Composable (Modifier) -> Unit = { m -> Text(terminalLine(line, t), style = DeskLinkType.monoBlock, color = t.terminalFg, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = m) }
                // The cursor sits at the end of the last line, as in the design.
                if (i == shown.lastIndex) Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    text(Modifier.weight(1f, fill = false))
                    Box(Modifier.size(width = 6.dp, height = 12.dp).background(t.terminalFg))
                } else text(Modifier)
            }
            if (shown.isEmpty()) Box(Modifier.size(width = 6.dp, height = 12.dp).background(t.terminalFg))
        }
    }
}

private val Radius18 = RoundedCornerShape(18.dp)

/** "10:42 ✓ build" / "$ cmd" / "PASS ...": the time dim, the check and PASS green, the prompt blue (the design's colours on the terminal ground). */
private fun terminalLine(line: String, t: org.desklink.mobile.ui.compose.DeskLinkColors) = buildAnnotatedString {
    val green = org.desklink.mobile.ui.compose.DarkTokens.mint
    val blue = Color(0xFF7AA2FF)
    val dim = Color(0xFF6B7488)
    var rest = line
    val time = Regex("^\\d{1,2}:\\d{2}").find(rest)
    if (time != null) { withStyle(androidx.compose.ui.text.SpanStyle(color = dim)) { append(time.value) }; rest = rest.removePrefix(time.value) }
    when {
        rest.startsWith("$") -> { withStyle(androidx.compose.ui.text.SpanStyle(color = blue)) { append("$") }; append(rest.removePrefix("$")) }
        rest.startsWith("PASS") -> { withStyle(androidx.compose.ui.text.SpanStyle(color = green)) { append("PASS") }; append(rest.removePrefix("PASS")) }
        else -> rest.forEach { ch -> if (ch == '\u2713') withStyle(androidx.compose.ui.text.SpanStyle(color = green)) { append(ch) } else append(ch) }
    }
}

/**
 * A list row: a 54 x 70 thumbnail (or [leading], [leadingSize]), title, a dim meta line and a chevron. [selected] lifts it onto strong glass
 * (the open item in a two-pane list). [flat] is Home's row on the page itself: no side inset, 15 dp above and below, title 14.5/600 and
 * meta 12/500 on one line each, a 16 dp chevron.
 */
@Composable
fun ListRow(
    title: String,
    meta: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    selected: Boolean = false,
    chevron: Boolean = true,
    flat: Boolean = false,
    leadingSize: androidx.compose.ui.unit.DpSize = androidx.compose.ui.unit.DpSize(54.dp, 70.dp),
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
) {
    val t = tokens
    Row(
        modifier.fillMaxWidth().clip(Radius16)
            .then(if (selected) Modifier.glass(Radius16, strong = true) else Modifier)
            .selectable(selected = selected, role = Role.Button, onClick = onClick)
            .then(if (flat) Modifier.padding(vertical = 15.dp) else Modifier.heightIn(min = 72.dp).padding(horizontal = 12.dp, vertical = 8.dp)),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        if (leading != null) Box(Modifier.size(leadingSize).clip(Radius12)) { leading() }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(if (flat) 0.dp else 2.dp)) {
            Text(title, style = if (flat) DeskLinkType.itemTitle else DeskLinkType.rowTitle, color = t.text, maxLines = if (flat) 1 else 2, overflow = TextOverflow.Ellipsis)
            Text(meta, style = if (flat) DeskLinkType.itemMeta else DeskLinkType.metaSmall, color = t.textDim, maxLines = if (flat) 1 else 2, overflow = TextOverflow.Ellipsis)
        }
        trailing?.invoke()
        if (chevron) Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = t.textFaint, modifier = Modifier.size(if (flat) 16.dp else 20.dp))
    }
}

/** A row of filters ("All", "Images", ...): one is selected. Scrolls sideways when it does not fit. */
@Composable
fun FilterChips(options: List<String>, selected: Int, onSelect: (Int) -> Unit, modifier: Modifier = Modifier) {
    Row(modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        options.forEachIndexed { i, label -> DeskFilterChip(label, i == selected, { onSelect(i) }) }
    }
}

/** The translucent, 28 dp rounded pane on the right of a two-pane screen (a PDF, a note, a terminal, a settings page). */
@Composable
fun DetailPane(modifier: Modifier = Modifier, padding: Dp = 20.dp, content: @Composable ColumnScope.() -> Unit) {
    val t = tokens
    Column(
        modifier.background(t.glass, Radius28).border(1.dp, t.hairline, Radius28).clip(Radius28).padding(padding),
        content = content,
    )
}
